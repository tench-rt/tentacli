use std::io::{ErrorKind, Read};

use anyhow::{Result, ensure};
use bzip2::read::BzDecoder;

use super::channel::{FRAGMENT, Live, RELIABLE, SEQUENCE};
use super::munge;
use super::opcodes::Connectionless;
use crate::client::prelude::*;

#[cfg(test)]
mod tests;

pub const OOB: [u8; 4] = [255; 4];
// TEN starts after the connection exchange. Preserve which svc_clientdata
// layout this stream uses without writing credentials or relying on a
// possibly changed local profile. Old recordings are always HLTV.
pub const PLAYER_LAYOUT: &str = r#"{"player":true}"#;
const SPLIT: [u8; 4] = [254, 255, 255, 255];
// ReHLDS net.h defines MAX_NORMAL_FRAGMENTS using the 128-byte
// CLIENT_FRAGMENT_SIZE_ONCONNECT. Apply NET_MAX_PAYLOAD after BZ2 as well.
const MAX_PAYLOAD: usize = 65536;
const MAX_NORMAL_FRAGMENTS: u16 = (MAX_PAYLOAD / 128) as u16;

#[derive(Default)]
struct Split {
    sequence: u32,
    parts: Vec<Option<Vec<u8>>>,
}

impl Split {
    // NET_GetLong in ReHLDS engine/net_ws.cpp. Split UDP datagrams can
    // arrive in any order. The high nibble is a zero-based piece number.
    fn push(&mut self, data: &[u8]) -> Option<Vec<u8>> {
        let sequence = u32::from_le_bytes(data.get(4..8)?.try_into().ok()?);
        let id = *data.get(8)? as usize;
        let (index, count) = (id >> 4, id & 15);
        if index >= count || data.len() <= 9 || data.len() > 4096 {
            return None;
        }
        if sequence != self.sequence || self.parts.len() != count {
            self.sequence = sequence;
            self.parts = vec![None; count];
        }
        self.parts[index].get_or_insert_with(|| data[9..].to_vec());
        if self.parts.iter().any(Option::is_none) {
            return None;
        }
        Some(self.parts.drain(..).flatten().flatten().collect())
    }
}

#[derive(Default)]
struct Fragments {
    count: u16,
    last: u16,
    bytes: Vec<u8>,
}

impl Fragments {
    // The reliable stream uses one-based IDs, unlike NET_GetLong. Each
    // fragment must be acknowledged before the server sends the next one.
    fn push(&mut self, id: u16, count: u16, part: &[u8]) -> Result<Vec<u8>> {
        ensure!(
            (1..=MAX_NORMAL_FRAGMENTS).contains(&count) && (1..=count).contains(&id),
            "Invalid GoldSrc fragment ID"
        );
        if id == 1 {
            self.count = count;
            self.last = 0;
            self.bytes.clear();
        }
        ensure!(
            count == self.count && id == self.last + 1,
            "Missing GoldSrc fragment"
        );
        ensure!(
            self.bytes.len() + part.len() <= MAX_PAYLOAD,
            "Oversized fragment stream"
        );
        let previous = self.bytes.len();
        self.bytes.extend_from_slice(part);
        if id != count {
            self.last = id;
            return Ok(Vec::new());
        }

        // NetChannel::CopyNormalFragments prefixes compressed sign-on data
        // with BZ2 and a NUL before the actual bzip2 stream.
        let result = if let Some(compressed) = self.bytes.strip_prefix(b"BZ2\0") {
            let mut expanded = Vec::new();
            if let Err(error) = BzDecoder::new(compressed)
                .take(MAX_PAYLOAD as u64 + 1)
                .read_to_end(&mut expanded)
            {
                // This datagram will not be acknowledged. Keep the accepted
                // prefix so the final fragment can be retransmitted.
                self.bytes.truncate(previous);
                return Err(error.into());
            }
            if expanded.len() > MAX_PAYLOAD {
                self.bytes.truncate(previous);
                anyhow::bail!("Oversized GoldSrc message");
            }
            expanded
        } else {
            std::mem::take(&mut self.bytes)
        };
        *self = Self::default();
        Ok(result)
    }

    fn unpack(&mut self, mut bytes: &[u8]) -> Result<Vec<u8>> {
        use byteorder::{LittleEndian as LE, ReadBytesExt};
        // Both stream headers precede the payload. Offsets refer to its
        // original start, even when both normal and file data are present.
        let mut streams = [None; 2];
        for stream in &mut streams {
            if bytes.read_u8()? != 0 {
                let count = bytes.read_u16::<LE>()?;
                let id = bytes.read_u16::<LE>()?;
                let offset = bytes.read_u16::<LE>()? as usize;
                let len = bytes.read_u16::<LE>()? as usize;
                *stream = Some((id, count, offset, len));
            }
        }
        // Validate both ranges before advancing the reliable stream. A bad
        // file range after a good normal fragment must not consume either.
        let mut start = 0;
        for &(_, _, offset, len) in streams.iter().flatten() {
            ensure!(
                offset >= start && len > 0 && offset + len <= bytes.len(),
                "Invalid GoldSrc fragment range"
            );
            start = offset + len;
        }
        let mut message = Vec::new();
        let mut start = 0;
        for (index, stream) in streams.into_iter().enumerate() {
            if let Some((id, count, offset, len)) = stream {
                message.extend_from_slice(&bytes[start..offset]);
                start = offset + len;
                // File transfers never become game commands or local files.
                if index == 0 {
                    message.extend(self.push(id, count, &bytes[offset..start])?);
                }
            }
        }
        message.extend_from_slice(&bytes[start..]);
        Ok(message)
    }
}

#[derive(Default)]
pub struct PacketReader {
    split: Split,
    fragments: Fragments,
    last: u32,
}

impl BytesRead for PacketReader {
    fn append(&mut self, buffer: &mut Vec<u8>, chunk: &[u8], ctx: &CtxMap) -> Result<()> {
        let assembled;
        let chunk = if chunk.starts_with(&SPLIT) {
            let Some(data) = self.split.push(chunk) else {
                return Ok(());
            };
            assembled = data;
            assembled.as_slice()
        } else {
            chunk
        };
        if chunk.starts_with(&OOB) {
            if chunk.len() > 4 {
                buffer.extend_from_slice(chunk);
            }
            return Ok(());
        }
        if chunk.len() < 8 || !ctx.get::<Live>().is_some_and(Live::connected) {
            return Ok(());
        }
        let header = u32::from_le_bytes(chunk[..4].try_into()?);
        let sequence = header & SEQUENCE;
        if sequence <= self.last {
            return Ok(());
        }
        let mut payload = chunk[8..].to_vec();
        munge::decode(&mut payload, sequence as u8);
        if header & FRAGMENT != 0 {
            if header & RELIABLE == 0 {
                return Ok(());
            }
            let Ok(message) = self.fragments.unpack(&payload) else {
                // Leave this sequence unacknowledged. The next valid packet
                // lets the sender detect the missing reliable transmission.
                return Ok(());
            };
            payload = message;
        }
        self.last = sequence;
        // A fragment without a completed message still needs a channel ACK.
        buffer.extend_from_slice(&chunk[..8]);
        buffer.extend(payload);
        Ok(())
    }

    fn read(&mut self, buffer: &mut [u8], ctx: &CtxMap) -> Result<Packet> {
        if buffer.len() < 5 {
            return Err(std::io::Error::from(ErrorKind::UnexpectedEof).into());
        }
        let mut packet = Packet::default();
        packet.set_packet_size(buffer.len());
        if buffer.starts_with(&OOB) {
            let tag = char::from(buffer[4]).to_string();
            let name = Connectionless::get_opcode_name(&tag).unwrap_or("CONNECTIONLESS");
            packet.set_opcode(tag.into());
            packet.set_packet_name(name.into());
            packet.set_body(buffer[5..].to_vec());
        } else {
            packet.set_packet_name("NETCHAN".into());
            if ctx.get::<Live>().is_some_and(|l| l.config.team.is_player()) {
                packet.set_json(PLAYER_LAYOUT.into());
            }
            packet.set_body(buffer.to_vec());
            packet.metadata.decompressed = true;
        }
        Ok(packet)
    }
}

pub struct PacketSerializer;

impl Serializer for PacketSerializer {
    fn serialize(&mut self, packet: &Packet, _: &CtxMap) -> Result<Vec<u8>> {
        Ok(packet.outgoing_body()?.to_vec())
    }

    fn disconnect_datagram(&self, ctx: &CtxMap) -> Option<Vec<u8>> {
        ctx.get::<Live>()?.farewell()
    }
}

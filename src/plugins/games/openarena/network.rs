use std::io::ErrorKind;

use crate::client::prelude::*;

use super::Session;
use super::huffman::compress_connect;

// A connectionless packet starts with -1. In a sequenced packet the high
// bit announces a fragment, followed by two little-endian 16-bit lengths.
const OOB: [u8; 4] = [0xff; 4];
const FRAGMENT: u32 = 1 << 31;
pub const FRAGMENT_SIZE: usize = 1300;
const MAX_MESSAGE: usize = 16384;

#[derive(Default)]
pub struct PacketReader {
    sequence: u32,
    fragments: Vec<u8>,
}

impl BytesRead for PacketReader {
    fn append(&mut self, buffer: &mut Vec<u8>, chunk: &[u8], ctx: &CtxMap) -> anyhow::Result<()> {
        // Each read is one UDP datagram. Never concatenate two short datagrams.
        if chunk.starts_with(&OOB) {
            if chunk.len() > OOB.len() {
                buffer.extend_from_slice(chunk);
            }
            return Ok(());
        }
        let session = Session::get(ctx)?;
        if !session.connected() || chunk.len() < 4 {
            return Ok(());
        }
        let header = u32::from_le_bytes(chunk[..4].try_into()?);
        let seq = header & !FRAGMENT;
        if seq <= session.incoming || seq < self.sequence {
            return Ok(());
        }
        let mut payload = &chunk[4..];
        if !session.config.game.legacy {
            if payload.len() < 4 || payload[..4] != checksum(session.challenge, seq).to_le_bytes() {
                return Ok(());
            }
            payload = &payload[4..];
        }
        if seq != self.sequence {
            self.sequence = seq;
            self.fragments.clear();
        }
        if header & FRAGMENT != 0 {
            if payload.len() < 4 {
                return Ok(());
            }
            let start = u16::from_le_bytes(payload[..2].try_into()?) as usize;
            let size = u16::from_le_bytes(payload[2..4].try_into()?) as usize;
            if start != self.fragments.len()
                || size > FRAGMENT_SIZE
                || start + size > MAX_MESSAGE
                || payload.len() != 4 + size
            {
                return Ok(());
            }
            self.fragments.extend_from_slice(&payload[4..]);
            // An exact multiple of 1300 ends with an empty fragment.
            if size == FRAGMENT_SIZE {
                return Ok(());
            }
            payload = &self.fragments;
        }
        if !payload.is_empty() {
            buffer.extend_from_slice(&seq.to_le_bytes());
            buffer.extend_from_slice(payload);
        }
        self.fragments.clear();
        Ok(())
    }

    fn read(&mut self, buffer: &mut [u8], _: &CtxMap) -> anyhow::Result<Packet> {
        if buffer.len() <= 4 {
            return Err(std::io::Error::from(ErrorKind::UnexpectedEof).into());
        }

        let mut packet = Packet::default();
        packet.set_packet_size(buffer.len());
        if let Some(data) = buffer.strip_prefix(&OOB) {
            let end = data
                .iter()
                .position(|b| b.is_ascii_whitespace() || *b == 0)
                .unwrap_or(data.len());
            let command = String::from_utf8_lossy(&data[..end]).to_ascii_lowercase();
            let name = match command.as_str() {
                "challengeresponse" => "CHALLENGE_RESPONSE",
                "connectresponse" => "CONNECT_RESPONSE",
                "print" => "PRINT",
                "disconnect" => "DISCONNECT",
                "inforesponse" => "INFO_RESPONSE",
                "statusresponse" => "STATUS_RESPONSE",
                _ => "CONNECTIONLESS",
            };
            packet.set_opcode(PacketOpcode::Text(command));
            packet.set_packet_name(name.into());
            packet.set_body(data.get(end + 1..).unwrap_or_default().to_vec());
        } else {
            // One netchan envelope can contain several service opcodes.
            packet.set_packet_name("SERVER_MESSAGE".into());
            packet.set_body(buffer.to_vec());
        }
        Ok(packet)
    }
}

pub struct PacketSerializer;

// Only the wire copy receives private userinfo. JSON and HEX retain
// placeholders of exactly the same length.
pub fn connect_payload(packet: &Packet, session: &Session) -> anyhow::Result<Vec<u8>> {
    let mut body = packet.content.body.clone();
    let connection = &session.config.connection;
    for (name, value) in [
        ("cl_guid", &connection.guid),
        ("password", &connection.password),
    ] {
        if value.is_empty() {
            continue;
        }
        let range = packet
            .metadata
            .offsets_info
            .get(name)
            .ok_or_else(|| anyhow::anyhow!("Missing {name} field"))?;
        let field = body
            .get_mut(range.offset..range.offset.saturating_add(range.size))
            .filter(|field| field.len() == value.len())
            .ok_or_else(|| anyhow::anyhow!("Invalid {name} field"))?;
        field.copy_from_slice(value.as_bytes());
    }
    Ok(compress_connect(&body))
}

impl Serializer for PacketSerializer {
    fn serialize(&mut self, packet: &Packet, ctx: &CtxMap) -> anyhow::Result<Vec<u8>> {
        let PacketOpcode::Text(command) = &packet.metadata.opcode else {
            return Ok(packet.outgoing_body()?.to_vec());
        };
        let mut wire = OOB.to_vec();
        wire.extend_from_slice(command.as_bytes());
        wire.push(b' ');
        // Only the quoted userinfo after the 12-byte prefix is compressed.
        if command == "connect" {
            wire.extend(connect_payload(packet, Session::get(ctx)?)?);
        } else {
            wire.extend_from_slice(&packet.content.body);
        }
        Ok(wire)
    }

    fn disconnect_datagram(&self, ctx: &CtxMap) -> Option<Vec<u8>> {
        let session = Session::get(ctx).ok()?;
        if !session.connected() {
            return None;
        }
        let mut session = session.clone();
        session.queue("disconnect".into()).ok()?;
        Some(session.reply(true).ok()?.content.encoded_body?.into_vec())
    }
}

// Modern ioquake3 carries this check after the sequence (and client qport).
pub fn checksum(challenge: u32, sequence: u32) -> u32 {
    challenge ^ sequence.wrapping_mul(challenge)
}

// The legacy channel mixes the last acknowledged command into its payload.
// Both directions leave the initial acknowledgement fields in the clear.
pub fn apply_mask(data: &mut [u8], start: usize, seed: u32, command: &str) {
    let mut key = seed as u8;
    let mut chars = command.bytes().cycle();
    for (i, byte) in data.iter_mut().enumerate().skip(start) {
        let c = match chars.next().unwrap_or_default() {
            b'%' | 128..=255 => b'.',
            c => c,
        };
        key ^= c << (i % 2);
        *byte ^= key;
    }
}

use std::io::{Error, ErrorKind};

use anyhow::{Result, ensure};

use super::opcodes::Opcode;
use crate::client::prelude::*;

// TcpProtocol.ProcessPackets limits the LE Int32 to 16 MiB. It includes
// the TNet opcode but excludes the length itself, even in a join burst.
const MAX_PAYLOAD: usize = 1 << 24;

pub(super) struct PacketReader;

impl BytesRead for PacketReader {
    fn read(&mut self, buffer: &mut [u8], _: &CtxMap) -> Result<Packet> {
        let incomplete = || Error::from(ErrorKind::UnexpectedEof);
        let prefix = buffer.first_chunk::<4>().ok_or_else(incomplete)?;
        let len = u32::from_le_bytes(*prefix) as usize;
        ensure!(
            (1..=MAX_PAYLOAD).contains(&len),
            "Invalid TNet length {len}"
        );
        let frame = buffer.get(4..4 + len).ok_or_else(incomplete)?;
        let id = frame[0];
        let mut packet = Packet::default();
        packet.set_packet_size(4 + len);
        packet.set_opcode(id.into());
        packet.set_packet_name(
            Opcode::get_opcode_name(id)
                .map(str::to_owned)
                .unwrap_or_else(|| format!("TNET_{id}")),
        );
        packet.set_body(frame[1..].to_vec());
        Ok(packet)
    }
}

pub(super) struct PacketSerializer;

impl Serializer for PacketSerializer {
    fn serialize(&mut self, packet: &Packet, _: &CtxMap) -> Result<Vec<u8>> {
        let id = u8::try_from(&packet.metadata.opcode)?;
        let body = packet.outgoing_body()?;
        ensure!(body.len() < MAX_PAYLOAD, "Oversized TNet packet");
        let mut frame = Vec::with_capacity(5 + body.len());
        frame.extend(((1 + body.len()) as u32).to_le_bytes());
        frame.push(id);
        frame.extend(body);
        Ok(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windward_tcp_length_counts_the_opcode_once() -> Result<()> {
        let mut bytes = [
            1,
            0,
            0,
            0,
            Opcode::RESPONSE_PING,
            2,
            0,
            0,
            0,
            Opcode::RESPONSE_JOIN_CHANNEL,
            1,
        ];
        let ctx = CtxMap::default();
        for n in 0..5 {
            assert!(
                PacketReader.is_incomplete(&PacketReader.read(&mut bytes[..n], &ctx).unwrap_err())
            );
        }
        let ping = PacketReader.read(&mut bytes, &ctx)?;
        assert_eq!(ping.metadata.packet_size, 5);
        assert!(ping.content.body.is_empty());
        let joined = PacketReader.read(&mut bytes[5..], &ctx)?;
        assert_eq!(joined.metadata.packet_name, "RESPONSE_JOIN_CHANNEL");
        assert_eq!(joined.content.body, [1]);
        assert_eq!(PacketSerializer.serialize(&joined, &ctx)?, &bytes[5..]);
        for invalid in [0, (MAX_PAYLOAD + 1) as u32, u32::MAX] {
            let error = PacketReader
                .read(&mut invalid.to_le_bytes(), &ctx)
                .unwrap_err();
            assert!(!PacketReader.is_incomplete(&error));
        }
        Ok(())
    }
}

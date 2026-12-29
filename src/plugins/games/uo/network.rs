use std::io::{Error, ErrorKind};

use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::huffman::Decoder;
use crate::plugins::games::uo::login::RelayKey;
use crate::plugins::games::uo::opcodes::{Opcode, packet_length};
use crate::plugins::games::uo::protocol;

#[derive(Default)]
pub(super) struct PacketReader {
    decoder: Option<Decoder>,
}

impl PacketReader {
    pub fn game() -> Self {
        Self {
            decoder: Some(Decoder::default()),
        }
    }
}

impl BytesRead for PacketReader {
    fn append(
        &mut self,
        buffer: &mut Vec<u8>,
        chunk: &[u8],
        context: &CtxMap,
    ) -> anyhow::Result<()> {
        if let Some(decoder) = &mut self.decoder
            && Config::get(context)?.common.compression
        {
            decoder.decode(chunk, buffer);
        } else {
            buffer.extend_from_slice(chunk);
        }
        Ok(())
    }

    fn read(&mut self, buffer: &mut [u8], context: &CtxMap) -> anyhow::Result<Packet> {
        let config = Config::get(context)?;
        let mut packet = read_packet(buffer, PacketType::Incoming, config)?;
        packet.metadata.decompressed = self.decoder.is_some() && config.common.compression;
        Ok(packet)
    }
}

pub(super) fn read_packet(
    buffer: &[u8],
    direction: PacketType,
    config: &Config,
) -> anyhow::Result<Packet> {
    let incomplete = || Error::from(ErrorKind::UnexpectedEof);
    let &opcode = buffer.first().ok_or_else(incomplete)?;
    let size = if direction == PacketType::Outgoing {
        // Earlier clients send a fixed 78-byte login. ServUO also registers
        // 0xCF with a variable-length prefix. Here we have the complete frame.
        if opcode == Opcode::ACCOUNT_LOGIN_EXTENDED
            && buffer.len() == 78
            && buffer[1..3] != 78u16.to_be_bytes()
        {
            78
        } else {
            protocol::client_length(opcode, config.game.version)
        }
    } else {
        config
            .packet_lengths
            .get(&opcode)
            .copied()
            .unwrap_or_else(|| packet_length(opcode, config.game.version))
    };

    let (header, size) = if size == 0 {
        let len = buffer.get(1..3).ok_or_else(incomplete)?;
        (3, u16::from_be_bytes([len[0], len[1]]) as usize)
    } else {
        (1, size as usize)
    };
    anyhow::ensure!(
        size >= header,
        "Invalid UO packet length {size} for 0x{opcode:02X}"
    );
    let body = buffer.get(header..size).ok_or_else(incomplete)?;

    let mut packet = Packet::default();
    packet.set_type(direction);
    packet.set_opcode(PacketOpcode::U8(opcode));
    packet.set_packet_size(size);
    packet.set_packet_name(
        Opcode::packet_name(opcode, direction, config.game.version)
            .map(str::to_owned)
            .unwrap_or_else(|| format!("UNKNOWN_0x{opcode:02X}")),
    );
    packet.set_body(body.to_vec());
    packet.set_json(format!(r#"{{"size":{size}}}"#));
    Ok(packet)
}

pub(super) struct PacketSerializer;

impl Serializer for PacketSerializer {
    fn serialize(&mut self, packet: &Packet, context: &CtxMap) -> anyhow::Result<Vec<u8>> {
        let body = &packet.content.body;
        let mut bytes = match packet.metadata.opcode {
            PacketOpcode::None => {
                // Both the legacy login seed and the game seed are unframed.
                return Ok(context
                    .get::<RelayKey>()
                    .map(|key| key.0.to_vec())
                    .unwrap_or_else(|| body.clone()));
            }
            PacketOpcode::U8(opcode) => {
                let size = protocol::client_length(opcode, Config::get(context)?.game.version);
                anyhow::ensure!(
                    size == 0 || size as usize == body.len() + 1,
                    "Invalid UO packet size for 0x{opcode:02X}"
                );
                protocol::frame(opcode, size == 0, body)?
            }
            _ => anyhow::bail!("Expected a one-byte UO opcode"),
        };

        // Only the transport gets credentials. The broadcast packet, including
        // its hex view, retains the redacted fields produced by the builders.
        if let PacketOpcode::U8(opcode @ (Opcode::ACCOUNT_LOGIN | Opcode::GAME_LOGIN)) =
            packet.metadata.opcode
        {
            let config = Config::get(context)?;
            let start = if opcode == Opcode::GAME_LOGIN {
                let key = context
                    .get::<RelayKey>()
                    .ok_or_else(|| anyhow::anyhow!("Missing UO relay key"))?;
                anyhow::ensure!(bytes.len() == 65, "Invalid game login size");
                bytes[1..5].copy_from_slice(&key.0);
                35
            } else {
                anyhow::ensure!(bytes.len() == 62, "Invalid account login size");
                31
            };
            let password = config.connection.password.as_bytes();
            anyhow::ensure!(password.len() <= 30, "UO password too long");
            bytes[start..start + 30].fill(0);
            bytes[start..start + password.len()].copy_from_slice(password);
        }
        Ok(bytes)
    }
}

pub(super) fn packets(mut batch: Vec<Packet>) -> HandlerOutput {
    for packet in &mut batch {
        if packet.metadata.packet_size != 0 {
            continue;
        }
        let header = match packet.metadata.opcode {
            PacketOpcode::None => 0,
            PacketOpcode::U8(Opcode::CLIENT_VERSION) => 3,
            _ => 1,
        };
        packet.set_packet_size(header + packet.content.body.len());
    }
    HandlerOutput::Packets(batch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn context() -> CtxMap {
        let mut ctx = CtxMap::default();
        ctx.insert(Arc::new(
            toml::from_str::<Config>(include_str!("connection.toml")).unwrap(),
        ));
        ctx
    }

    #[test]
    fn split_and_coalesced_frames() {
        let ctx = context();
        let mut reader = PacketReader::default();
        for mut bytes in [vec![0xA8, 0, 6, 0x5D, 0, 0], vec![0x82, 3]] {
            for i in 0..bytes.len() {
                let error = reader.read(&mut bytes[..i], &ctx).unwrap_err();
                assert!(reader.is_incomplete(&error));
            }
            let len = bytes.len();
            bytes.push(0x55);
            let packet = reader.read(&mut bytes, &ctx).unwrap();
            assert_eq!(packet.metadata.packet_size, len);
            assert_eq!(
                reader
                    .read(&mut bytes[len..], &ctx)
                    .unwrap()
                    .metadata
                    .packet_size,
                1
            );
        }
        for size in 0..3 {
            let error = reader.read(&mut [0xA8, 0, size], &ctx).unwrap_err();
            assert!(!reader.is_incomplete(&error));
        }
    }

    #[test]
    fn game_stream_is_decoded_before_framing() {
        let mut ctx = context();
        let mut reader = PacketReader::game();
        let mut buffer = Vec::new();
        // One block contains LOGIN_COMPLETE followed by PING.
        for byte in [0x44, 0x3B, 0x1A] {
            reader.append(&mut buffer, &[byte], &ctx).unwrap();
        }
        let packet = reader.read(&mut buffer, &ctx).unwrap();
        assert_eq!(packet.metadata.packet_name, "LOGIN_COMPLETE");
        let packet = reader.read(&mut buffer[1..], &ctx).unwrap();
        assert_eq!(packet.metadata.packet_name, "PING");
        assert!(packet.metadata.decompressed);
        assert_eq!(packet.content.body, [0]);

        let config = Arc::get_mut(ctx.get_mut::<Arc<Config>>().unwrap()).unwrap();
        config.common.compression = false;
        config.game.version = [6, 0, 14, 1];
        config.packet_lengths.insert(0xFF, 2);
        let mut raw = PacketReader::game();
        let packet = raw.read(&mut [0xB9, 0, 1], &ctx).unwrap();
        assert_eq!(packet.content.body, [0, 1]);
        assert!(!packet.metadata.decompressed);
        let packet = raw.read(&mut [0xFF, 42], &ctx).unwrap();
        assert_eq!(packet.metadata.packet_name, "UNKNOWN_0xFF");
        assert_eq!(packet.content.body, [42]);
    }
}

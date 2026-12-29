use std::io::{Error, ErrorKind};

use anyhow::{Result, ensure};

use super::opcodes::{Module, Opcode};
use crate::client::prelude::*;

pub(super) struct PacketReader;

impl BytesRead for PacketReader {
    fn read(&mut self, buffer: &mut [u8], _: &CtxMap) -> Result<Packet> {
        // NetMessage.SendData includes both the little-endian length and the
        // message ID in the length. A single TCP read can contain many frames.
        let incomplete = || Error::from(ErrorKind::UnexpectedEof);
        let prefix = buffer.get(..2).ok_or_else(incomplete)?;
        let size = usize::from(u16::from_le_bytes([prefix[0], prefix[1]]));
        ensure!(size >= 3, "Invalid Terraria frame length {size}");
        let frame = buffer.get(..size).ok_or_else(incomplete)?;
        let id = frame[2];
        let mut packet = Packet::default();
        packet.set_type(PacketType::Incoming);
        packet.set_packet_size(size);
        if id == Opcode::NET_MODULES {
            ensure!(size >= 5, "Truncated Terraria net module header");
            let module = u16::from_le_bytes([frame[3], frame[4]]);
            let key = (u32::from(id) << 16) | u32::from(module);
            packet.set_opcode(key.into());
            packet.set_packet_name(
                Module::get_opcode_name(key)
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("NET_MODULE_{module}")),
            );
            packet.set_body(frame[5..].to_vec());
        } else {
            packet.set_opcode(id.into());
            packet.set_packet_name(
                Opcode::get_opcode_name(id)
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("UNKNOWN_{id}")),
            );
            packet.set_body(frame[3..].to_vec());
        }
        Ok(packet)
    }
}

pub(super) struct PacketSerializer;

impl Serializer for PacketSerializer {
    fn serialize(&mut self, packet: &Packet, _: &CtxMap) -> Result<Vec<u8>> {
        let body = packet.outgoing_body()?;
        let mut frame = vec![0, 0];
        match packet.metadata.opcode {
            PacketOpcode::U8(id) => frame.push(id),
            PacketOpcode::U32(key) if key >> 16 == u32::from(Opcode::NET_MODULES) => {
                frame.push(Opcode::NET_MODULES);
                frame.extend((key as u16).to_le_bytes());
            }
            _ => anyhow::bail!("Expected a Terraria message ID"),
        }
        let size = u16::try_from(body.len() + frame.len())?;
        frame[..2].copy_from_slice(&size.to_le_bytes());
        frame.extend(body);
        Ok(frame)
    }
}

use binrw::BinRead;
use serde::Serialize;

use super::decode::Decode;
use super::frame;
use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct SoundProcessor;

impl Processor for SoundProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let Some(tag) = frame::tag(opcode) else {
            return Ok(vec![]);
        };
        let decode = Decode(match tag {
            Opcode::SNDP => |p| Position::unpack(p).map(drop),
            Opcode::SNEL => |p| Attached::unpack(p).map(drop),
            Opcode::SNDG | Opcode::SNDN => |p| Global::unpack(p).map(drop),
            _ => return Ok(vec![]),
        });
        Ok(vec![Box::new(decode)])
    }
}

// SNDP sends integer world coordinates, unlike ENTU's fixed-point positions.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Position {
    x: i32,
    y: i32,
    sound: u16,
    volume: u8,
}

// SNEL identifies an emitter by UID. stationOpenSound and net.cpp use
// a 16-bit volume here, unlike the final one-byte volume in SNDP/SNDG.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Attached {
    sound: u16,
    uid: u32,
    volume: u16,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Global {
    sound: u16,
    volume: u8,
}

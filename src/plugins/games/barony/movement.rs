use binrw::BinRead;
use serde::Serialize;

use super::decode::Decode;
use super::fields::Fixed;
use super::frame;
use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct MovementProcessor;

impl Processor for MovementProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let Some(tag) = frame::tag(opcode) else {
            return Ok(vec![]);
        };
        let decode = Decode(match tag {
            Opcode::PMOV | Opcode::GMOV => |p| Correction::unpack(p).map(drop),
            Opcode::TELE => |p| Teleport::unpack(p).map(drop),
            Opcode::SHLD | Opcode::SNEK => |p| Stance::unpack(p).map(drop),
            _ => return Ok(vec![]),
        });
        Ok(vec![Box::new(decode)])
    }

    fn inspect_outgoing(&self, packet: &mut Packet, _: &CtxMap) -> anyhow::Result<()> {
        let Some(tag) = frame::tag(&packet.metadata.opcode) else {
            return Ok(());
        };
        let decode = Decode(match tag {
            Opcode::PMOV => |p| Move::unpack(p).map(drop),
            Opcode::GMOV => |p| GhostMove::unpack(p).map(drop),
            Opcode::GHOS | Opcode::REZZ => |p| Spawn::unpack(p).map(drop),
            Opcode::SHLD | Opcode::SNEK => |p| Stance::unpack(p).map(drop),
            _ => return Ok(()),
        });
        decode.apply(packet)
    }
}

// The server corrects only X and Y in 1/32 world units. The same client tags
// also carry velocity, facing and a level identifier.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Correction {
    x: Fixed<i16, 32>,
    y: Fixed<i16, 32>,
}

// TELE specifies a tile and whole degrees rather than ENTU's radians.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Teleport {
    tile_x: u8,
    tile_y: u8,
    yaw_degrees: i16,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Stance {
    player: u8,
    active: u8,
}

// Client movement is inspected from recordings only. Velocity and angles
// use 1/128 precision, distinct from the host's ENTU layout.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Move {
    player: u8,
    level: u8,
    x: Fixed<i16, 32>,
    y: Fixed<i16, 32>,
    vel_x: Fixed<i16, 128>,
    vel_y: Fixed<i16, 128>,
    yaw: Fixed<i16, 128>,
    pitch: Fixed<i16, 128>,
    secret_level: u8,
}

// Only GMOV carries the extra ghost flags byte.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct GhostMove {
    player: u8,
    level: u8,
    x: Fixed<i16, 32>,
    y: Fixed<i16, 32>,
    vel_x: Fixed<i16, 128>,
    vel_y: Fixed<i16, 128>,
    yaw: Fixed<i16, 128>,
    pitch: Fixed<i16, 128>,
    secret_level: u8,
    ghost_flags: u8,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Spawn {
    player: u8,
    level: u8,
    tile_x: u16,
    tile_y: u16,
    secret_level: u8,
}

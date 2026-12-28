use binrw::BinRead;
use serde::Serialize;

use super::decode::Decode;
use super::fields::Fixed;
use super::frame;
use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct ParticleProcessor;

impl Processor for ParticleProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let Some(tag) = frame::tag(opcode) else {
            return Ok(vec![]);
        };
        let decode = Decode(match tag {
            Opcode::SPPE => |p| Attached::unpack(p).map(drop),
            Opcode::SPPL => |p| Located::unpack(p).map(drop),
            Opcode::SPGB => |p| Fragment::unpack(p).map(drop),
            Opcode::MAGE => |p| Burst::unpack(p).map(drop),
            Opcode::MAGB => |p| EntityBurst::unpack(p).map(drop),
            Opcode::FOCI => |p| Focus::unpack(p).map(drop),
            Opcode::SLEZ => |p| Sleep::unpack(p).map(drop),
            _ => return Ok(vec![]),
        });
        Ok(vec![Box::new(decode)])
    }
}

// The effect sprite describes the particles, never the source entity.
// optional_uid is overloaded (e.g. a duration), so it is not indexed as
// an object reference until the particle type establishes its meaning.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Attached {
    uid: u32,
    particle_type: u8,
    particle_sprite: u16,
    optional_uid: u32,
    duration: u32,
    optional_data: u32,
}

// SPPL swaps the optional word order and uses unscaled world positions.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Located {
    x: i16,
    y: i16,
    z: i16,
    particle_type: u8,
    particle_sprite: u16,
    duration: u32,
    optional_data: u32,
    optional_uid: u32,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Fragment {
    x: i16,
    y: i16,
    z: i16,
    particle_sprite: i16,
    // Bit 0 selects a 2D image. Bit 1 controls the fragment's animation.
    flags: u8,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Burst {
    x: i16,
    y: i16,
    z: i16,
    particle_sprite: u32,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct EntityBurst {
    uid: u32,
    particle_sprite: u32,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Sleep {
    x: i16,
    y: i16,
    z: i16,
}

// Unlike SPPL, net.cpp reads unsigned 1/32 positions and 1/256 direction.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Focus {
    uid: u32,
    x: Fixed<u16, 32>,
    y: Fixed<u16, 32>,
    z: Fixed<u16, 32>,
    direction: Fixed<u16, 256>,
    particle_sprite: u16,
    seed: u32,
    velocity_bonus: Fixed<u16, 256>,
}

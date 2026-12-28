use binrw::BinRead;
use serde::Serialize;

use super::decode::Decode;
use super::fields::{Fixed, HexTail, List};
use super::frame;
use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct EntityProcessor;

impl Processor for EntityProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let Some(tag) = frame::tag(opcode) else {
            return Ok(vec![]);
        };
        let decode = Decode(match tag {
            Opcode::GHFS => |p| GhostFloat::unpack(p).map(drop),
            Opcode::ENTU => |p| Update::unpack(p).map(drop),
            Opcode::ENTA => |p| Appearance::unpack(p).map(drop),
            Opcode::ENSF => |p| StatFlag::unpack(p).map(drop),
            Opcode::ENTD => |p| Reference::unpack(p).map(drop),
            Opcode::ENTS => |p| Skill::unpack(p).map(drop),
            Opcode::ENFS => |p| FloatSkill::unpack(p).map(drop),
            Opcode::ENTF => |p| Flag::unpack(p).map(drop),
            Opcode::ENTB => |p| BodyPart::unpack(p).map(drop),
            Opcode::BDYI => |p| BodyParts::unpack(p).map(drop),
            _ => return Ok(vec![]),
        });
        Ok(vec![Box::new(decode)])
    }

    fn inspect_outgoing(&self, packet: &mut Packet, _: &CtxMap) -> anyhow::Result<()> {
        let Some(tag) = frame::tag(&packet.metadata.opcode) else {
            return Ok(());
        };
        let decode = Decode(match tag {
            Opcode::CKIR | Opcode::CKOR | Opcode::ENTE => |p| Selection::unpack(p).map(drop),
            _ => return Ok(()),
        });
        decode.apply(packet)
    }
}

// net.cpp sends positions and velocities in 1/32 world units, scale in 1/128,
// angles in 1/256 radians and focal offsets in 1/8 units.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Update {
    uid: u32,
    sprite: u16,
    x: Fixed<i16, 32>,
    y: Fixed<i16, 32>,
    z: Fixed<i16, 32>,
    size_x: i8,
    size_y: i8,
    scale_x: Fixed<u8, 128>,
    scale_y: Fixed<u8, 128>,
    scale_z: Fixed<u8, 128>,
    yaw: Fixed<i16, 256>,
    pitch: Fixed<i16, 256>,
    roll: Fixed<i16, 256>,
    focal_x: Fixed<i8, 8>,
    focal_y: Fixed<i8, 8>,
    focal_z: Fixed<i8, 8>,
    // Death ghosts also pack state and skill[10] into the upper bytes.
    skill_2: u32,
    flags_0_7: u8,
    flags_8_15: u8,
    server_ticks: u32,
    vel_x: Fixed<i16, 32>,
    vel_y: Fixed<i16, 32>,
    vel_z: Fixed<i16, 32>,
    // v5.0.2 places the third flag byte after the velocity vector.
    flags_16_23: u8,
    #[serde(skip_serializing_if = "HexTail::is_empty")]
    payload_hex: HexTail,
}

// net.cpp writes a 32-bit sprite for ENTA but only 16 bits in ENTU.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Appearance {
    uid: u32,
    sprite: u32,
}

// ENSF addresses Stat::MISC_FLAGS, separate from ENTF's one-byte booleans.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct StatFlag {
    uid: u32,
    flag: u8,
    value: u32,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Reference {
    uid: u32,
}

// The same index can mean different things for doors and levers. The event
// tracker resolves the entity behavior by UID before describing the update.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Skill {
    uid: u32,
    skill: u8,
    value: u32,
}

// ENFS encodes an fskill with eight fractional bits.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct FloatSkill {
    uid: u32,
    skill: u8,
    value: Fixed<i16, 256>,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Flag {
    uid: u32,
    flag: u8,
    value: u8,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct BodyPart {
    uid: u32,
    body_part: u8,
    sprite: u32,
    flags: u8,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct BodyParts {
    uid: u32,
    // There is no count byte. Each remaining word identifies one child.
    #[br(parse_with = binrw::helpers::until_eof, map = |ids: Vec<u32>| List(ids))]
    #[serde(skip_serializing_if = "List::is_empty")]
    bodypart_uids: List<u32>,
}

// Selection and existence checks refer to the same player and entity fields.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Selection {
    player: u8,
    uid: u32,
}

// GHFS is a ghost bounce, encoded as an unsigned 1/256 float skill.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct GhostFloat {
    uid: u32,
    skill: u8,
    value: Fixed<u16, 256>,
}

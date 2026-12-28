use binrw::BinRead;
use serde::Serialize;

use super::decode::Decode;
use super::entity::Reference;
use super::fields::TailText;
use super::frame;
use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct FollowerProcessor;

impl Processor for FollowerProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let Some(tag) = frame::tag(opcode) else {
            return Ok(vec![]);
        };
        let decode = Decode(match tag {
            Opcode::SUMM => |p| Summon::unpack(p).map(drop),
            Opcode::COMD => |p| Reference::unpack(p).map(drop),
            Opcode::LEAD => |p| Recruit::unpack(p).map(drop),
            Opcode::LDEL => |p| Release::unpack(p).map(drop),
            Opcode::NPCI => |p| Initialize::unpack(p).map(drop),
            Opcode::NPCU => |p| Health::unpack(p).map(drop),
            _ => return Ok(vec![]),
        });
        Ok(vec![Box::new(decode)])
    }
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Summon {
    monster_type: u32,
    x: i32,
    y: i32,
    uid: u32,
}

// NPCI repeats the follower's stats when entering a level. The monster
// type here occupies a single byte despite SUMM's 32-bit type.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Initialize {
    uid: u32,
    level: u8,
    hp: i16,
    max_hp: i16,
    monster_type: u8,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Health {
    uid: u32,
    hp: i16,
    max_hp: i16,
}

// LEAD and LDEL are addressed to the leader's client. They carry the
// follower UID, not the leader's slot. A leading '$' is a special NPC key.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Recruit {
    uid: u32,
    monster_type: u32,
    name: TailText,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Release {
    uid: u32,
}

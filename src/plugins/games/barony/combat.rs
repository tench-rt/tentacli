use binrw::BinRead;
use serde::Serialize;

use super::decode::Decode;
use super::fields::{Fixed, HexTail, TailText};
use super::frame;
use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct CombatProcessor;

impl Processor for CombatProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let Some(tag) = frame::tag(opcode) else {
            return Ok(vec![]);
        };
        let decode = Decode(match tag {
            Opcode::DMGG => |p| DamageNumber::unpack(p).map(drop),
            Opcode::ENHP => |p| TargetHealth::unpack(p).map(drop),
            Opcode::DAMI => |p| DamageIndicator::unpack(p).map(drop),
            Opcode::MKIL => |p| Kill::unpack(p).map(drop),
            Opcode::UDIE => |p| Death::unpack(p).map(drop),
            _ => return Ok(vec![]),
        });
        Ok(vec![Box::new(decode)])
    }

    fn inspect_outgoing(&self, packet: &mut Packet, _: &CtxMap) -> anyhow::Result<()> {
        let Some(tag) = frame::tag(&packet.metadata.opcode) else {
            return Ok(());
        };
        let decode = Decode(match tag {
            Opcode::ATAK => |p| Attack::unpack(p).map(drop),
            Opcode::SPEL => |p| {
                if p.content.body.len() == 6 {
                    Cast::unpack(p).map(drop)
                } else {
                    TargetedCast::unpack(p).map(drop)
                }
            },
            _ => return Ok(()),
        });
        decode.apply(packet)
    }
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct TargetHealth {
    hp: i16,
    max_hp: i16,
    old_hp: i16,
    uid: u32,
    // Bit 0 is priority. The remaining bits encode the gib type when enabled.
    damage_flags: u8,
    // Unlike UPEF these are big-endian words (net.cpp, ENHP). Each mask
    // spans five words, placing the target name at datagram byte 55.
    status_effects: [u32; 5],
    low_duration_effects: [u32; 5],
    name: TailText,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct DamageIndicator {
    x: i32,
    y: i32,
    damage_indicator: u8,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Kill {
    monster_type: u8,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Death {
    killer_type: u32,
    #[serde(skip_serializing_if = "HexTail::is_empty")]
    payload_hex: HexTail,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Attack {
    player: u8,
    pose: u8,
    charge: u8,
    weapon: u32,
    appearance: u32,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Cast {
    player: u8,
    spell: u32,
    spellbook: u8,
}

// The extended SPEL includes positions in 1/256 world units and a target.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct TargetedCast {
    player: u8,
    spell: u32,
    spellbook: u8,
    caster_x: Fixed<i32, 256>,
    caster_y: Fixed<i32, 256>,
    target_x: Fixed<i32, 256>,
    target_y: Fixed<i32, 256>,
    target_uid: u32,
    wall_direction: u8,
    optional_data: u8,
    overcharge: u8,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct DamageNumber {
    uid: u32,
    damage: i16,
    gib: u8,
    display: u8,
}

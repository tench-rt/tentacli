mod clear_revenge;
mod damage_ack;
mod death;
mod debuff_damage;
mod dodge;
mod heal;
mod healing_effect;
mod hit_npc;
mod hurt;
mod mana_effect;
mod number;
mod revenge;
mod text;
mod types;

use crate::client::prelude::*;
use crate::plugins::games::terraria::opcodes::Opcode;

pub(super) struct CombatProcessor;

impl Processor for CombatProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::DAMAGE_NPC) => vec![Box::new(hit_npc::Handler)],
            PacketOpcode::U8(Opcode::PLAYER_HEAL) => vec![Box::new(healing_effect::Handler)],
            PacketOpcode::U8(Opcode::MANA_EFFECT) => vec![Box::new(mana_effect::Handler)],
            PacketOpcode::U8(Opcode::SYNC_DODGE) => vec![Box::new(dodge::Handler)],
            PacketOpcode::U8(Opcode::HEAL_PLAYER) => vec![Box::new(heal::Handler)],
            PacketOpcode::U8(Opcode::COMBAT_TEXT_INT) => vec![Box::new(number::Handler)],
            PacketOpcode::U8(Opcode::PLAYER_HURT_V2) => vec![Box::new(hurt::Handler)],
            PacketOpcode::U8(Opcode::PLAYER_DEATH_V2) => vec![Box::new(death::Handler)],
            PacketOpcode::U8(Opcode::COMBAT_TEXT_STRING) => vec![Box::new(text::Handler)],
            PacketOpcode::U8(Opcode::SYNC_REVENGE_MARKER) => vec![Box::new(revenge::Handler)],
            PacketOpcode::U8(Opcode::REMOVE_REVENGE_MARKER) => {
                vec![Box::new(clear_revenge::Handler)]
            }
            PacketOpcode::U8(Opcode::NPC_DEBUFF_DAMAGE) => vec![Box::new(debuff_damage::Handler)],
            PacketOpcode::U8(Opcode::DAMAGE_NPC_ACK) => vec![Box::new(damage_ack::Handler)],
            _ => vec![],
        })
    }
}

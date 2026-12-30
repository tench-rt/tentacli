mod bounce_glyph_trap;
mod death;
mod hit_mob;
mod mob_attack;
mod mount_mob_jump;
mod player_attack_handler;
mod player_stop_attack;
mod refresh_combat;
mod show_attack;
mod show_attack_only_item;
mod show_dps;
mod show_item_level_interact;
mod show_item_mob_interact;
pub(super) mod types;
mod void_phasing_staff;

use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct CombatProcessor;

impl Processor for CombatProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match u16::try_from(opcode)? {
            Opcode::SHOW_ATTACK => vec![Box::new(show_attack::Handler)],
            Opcode::SHOW_ITEM_LEVEL_INTERACT => vec![Box::new(show_item_level_interact::Handler)],
            Opcode::SHOW_ITEM_MOB_INTERACT => vec![Box::new(show_item_mob_interact::Handler)],
            Opcode::PLAYER_ATTACK_HANDLER => vec![Box::new(player_attack_handler::Handler)],
            Opcode::PLAYER_STOP_ATTACK => vec![Box::new(player_stop_attack::Handler)],
            Opcode::SHOW_ATTACK_ONLY_ITEM => vec![Box::new(show_attack_only_item::Handler)],
            Opcode::MOUNT_MOB_JUMP => vec![Box::new(mount_mob_jump::Handler)],
            Opcode::SHOW_DPS => vec![Box::new(show_dps::Handler)],
            Opcode::BOUNCE_GLYPH_TRAP => vec![Box::new(bounce_glyph_trap::Handler)],
            Opcode::VOID_PHASING_STAFF => vec![Box::new(void_phasing_staff::Handler)],
            Opcode::HIT_MOB => vec![Box::new(hit_mob::Handler)],
            Opcode::MOB_ATTACK => vec![Box::new(mob_attack::Handler)],
            Opcode::DEATH => vec![Box::new(death::Handler)],
            Opcode::REFRESH_COMBAT => vec![Box::new(refresh_combat::Handler)],
            _ => vec![],
        })
    }
}

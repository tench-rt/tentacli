mod ability;
mod deep_frost_aim_update;
mod follow_update;
mod health;
mod human_work_update;
mod jump;
mod mana;
mod mount;
mod movement;
pub(super) mod network_fields;
mod path_break_down_hit;
mod player_mob_interact;
mod remove_mob;
mod resilience;
pub(super) mod spawn_mob;
mod species;
mod trough_feed;
pub(super) mod types;
mod use_life;
mod use_mana;

use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct MobProcessor;

impl Processor for MobProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match u16::try_from(opcode)? {
            Opcode::SPAWN_MOB => vec![Box::new(spawn_mob::Handler)],
            Opcode::REMOVE_MOB => vec![Box::new(remove_mob::Handler)],
            Opcode::MOB_MOVEMENT => vec![Box::new(movement::Handler)],
            Opcode::MOB_HEALTH => vec![Box::new(health::Handler)],
            Opcode::MOB_RESILIENCE => vec![Box::new(resilience::Handler)],
            Opcode::MOB_MANA => vec![Box::new(mana::Handler)],
            Opcode::MOB_USE_MANA => vec![Box::new(use_mana::Handler)],
            Opcode::MOB_USE_LIFE => vec![Box::new(use_life::Handler)],
            Opcode::MOB_NETWORK_FIELDS => vec![Box::new(network_fields::Handler)],
            Opcode::MOB_ABILITY => vec![Box::new(ability::Handler)],
            Opcode::PLAYER_MOB_INTERACT => vec![Box::new(player_mob_interact::Handler)],
            Opcode::MOB_MOUNT => vec![Box::new(mount::Handler)],
            Opcode::MOB_FOLLOW_UPDATE => vec![Box::new(follow_update::Handler)],
            Opcode::TROUGH_FEED => vec![Box::new(trough_feed::Handler)],
            Opcode::MOB_JUMP => vec![Box::new(jump::Handler)],
            Opcode::HUMAN_WORK_UPDATE => vec![Box::new(human_work_update::Handler)],
            Opcode::MOB_PATH_BREAK_DOWN_HIT => vec![Box::new(path_break_down_hit::Handler)],
            Opcode::DEEP_FROST_AIM_UPDATE => vec![Box::new(deep_frost_aim_update::Handler)],
            _ => vec![],
        })
    }
}

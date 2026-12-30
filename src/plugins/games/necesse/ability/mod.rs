mod active_mount_ability;
mod active_mount_ability_stopped;
mod active_mount_ability_update;
mod active_set_buff_ability;
mod active_set_buff_ability_stopped;
mod active_set_buff_ability_update;
mod active_trinket_buff_ability;
mod active_trinket_buff_ability_stopped;
mod active_trinket_buff_ability_update;
mod blink_scepter;
mod buff_ability;
mod fire_arachnid_web_bow;
mod fire_death_ripper;
mod fire_emerald_wand;
mod fire_shard_cannon;
mod fire_six_shooter;
mod force_of_wind;
mod ghost_boots;
mod mount_ability;

use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct AbilityProcessor;

impl Processor for AbilityProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match u16::try_from(opcode)? {
            Opcode::FORCE_OF_WIND => vec![Box::new(force_of_wind::Handler)],
            Opcode::GHOST_BOOTS => vec![Box::new(ghost_boots::Handler)],
            Opcode::BLINK_SCEPTER => vec![Box::new(blink_scepter::Handler)],
            Opcode::BUFF_ABILITY => vec![Box::new(buff_ability::Handler)],
            Opcode::MOUNT_ABILITY => vec![Box::new(mount_ability::Handler)],
            Opcode::ACTIVE_SET_BUFF_ABILITY => vec![Box::new(active_set_buff_ability::Handler)],
            Opcode::ACTIVE_TRINKET_BUFF_ABILITY => {
                vec![Box::new(active_trinket_buff_ability::Handler)]
            }
            Opcode::ACTIVE_MOUNT_ABILITY => vec![Box::new(active_mount_ability::Handler)],
            Opcode::ACTIVE_SET_BUFF_ABILITY_UPDATE => {
                vec![Box::new(active_set_buff_ability_update::Handler)]
            }
            Opcode::ACTIVE_TRINKET_BUFF_ABILITY_UPDATE => {
                vec![Box::new(active_trinket_buff_ability_update::Handler)]
            }
            Opcode::ACTIVE_MOUNT_ABILITY_UPDATE => {
                vec![Box::new(active_mount_ability_update::Handler)]
            }
            Opcode::ACTIVE_SET_BUFF_ABILITY_STOPPED => {
                vec![Box::new(active_set_buff_ability_stopped::Handler)]
            }
            Opcode::ACTIVE_TRINKET_BUFF_ABILITY_STOPPED => {
                vec![Box::new(active_trinket_buff_ability_stopped::Handler)]
            }
            Opcode::ACTIVE_MOUNT_ABILITY_STOPPED => {
                vec![Box::new(active_mount_ability_stopped::Handler)]
            }
            Opcode::FIRE_DEATH_RIPPER => vec![Box::new(fire_death_ripper::Handler)],
            Opcode::FIRE_ARACHNID_WEB_BOW => vec![Box::new(fire_arachnid_web_bow::Handler)],
            Opcode::FIRE_SIX_SHOOTER => vec![Box::new(fire_six_shooter::Handler)],
            Opcode::FIRE_SHARD_CANNON => vec![Box::new(fire_shard_cannon::Handler)],
            Opcode::FIRE_EMERALD_WAND => vec![Box::new(fire_emerald_wand::Handler)],
            _ => vec![],
        })
    }
}

mod appearance;
mod auto_open_doors;
mod creative_player_settings;
mod die;
mod download_character_response;
pub(super) mod general;
mod hotbar_locked;
mod hunger;
mod level_change;
mod movement;
pub(super) mod player_sync;
mod private_sync;
mod pvp;
mod respawn;
mod spawn_player;
mod spawn_player_receipt;
pub(super) mod types;

use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct PlayerProcessor;

impl Processor for PlayerProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match u16::try_from(opcode)? {
            Opcode::PLAYER_GENERAL => vec![Box::new(general::Handler)],
            Opcode::PLAYER_APPEARANCE => vec![Box::new(appearance::Handler)],
            Opcode::DOWNLOAD_CHARACTER_RESPONSE => {
                vec![Box::new(download_character_response::Handler)]
            }
            Opcode::PLAYER_MOVEMENT => vec![Box::new(movement::Handler)],
            Opcode::SPAWN_PLAYER => vec![Box::new(spawn_player::Handler)],
            Opcode::SPAWN_PLAYER_RECEIPT => vec![Box::new(spawn_player_receipt::Handler)],
            Opcode::PLAYER_SYNC => vec![Box::new(player_sync::Handler)],
            Opcode::PLAYER_PRIVATE_SYNC => vec![Box::new(private_sync::Handler)],
            Opcode::PLAYER_LEVEL_CHANGE => vec![Box::new(level_change::Handler)],
            Opcode::PLAYER_HUNGER => vec![Box::new(hunger::Handler)],
            Opcode::PLAYER_RESPAWN => vec![Box::new(respawn::Handler)],
            Opcode::PLAYER_DIE => vec![Box::new(die::Handler)],
            Opcode::PLAYER_PVP => vec![Box::new(pvp::Handler)],
            Opcode::PLAYER_AUTO_OPEN_DOORS => vec![Box::new(auto_open_doors::Handler)],
            Opcode::PLAYER_HOTBAR_LOCKED => vec![Box::new(hotbar_locked::Handler)],
            Opcode::CREATIVE_PLAYER_SETTINGS => vec![Box::new(creative_player_settings::Handler)],
            _ => vec![],
        })
    }
}

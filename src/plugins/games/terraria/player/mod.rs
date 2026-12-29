mod active;
mod dead;
mod identity;
mod life;
mod loadout;
mod luck;
mod mana;
mod minion_rest;
mod minion_target;
mod platform;
mod pvp;
mod quests;
mod spawn;
mod spectate;
mod stealth;
mod talk;
mod team;
mod zone;

pub(super) use identity::identity;
pub(super) use life::life;
pub(super) use spawn::spawn;

use crate::client::prelude::*;
use crate::plugins::games::terraria::opcodes::Opcode;

pub(super) struct PlayerProcessor;

impl Processor for PlayerProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::SYNC_PLAYER) => vec![Box::new(identity::Handler)],
            PacketOpcode::U8(Opcode::PLAYER_SPAWN) => vec![Box::new(spawn::Handler)],
            PacketOpcode::U8(Opcode::PLAYER_ACTIVE) => vec![Box::new(active::Handler)],
            PacketOpcode::U8(Opcode::PLAYER_LIFE) => vec![Box::new(life::Handler)],
            PacketOpcode::U8(Opcode::TOGGLE_PVP) => vec![Box::new(pvp::Handler)],
            PacketOpcode::U8(Opcode::SYNC_PLAYER_ZONE) => vec![Box::new(zone::Handler)],
            PacketOpcode::U8(Opcode::SYNC_TALK_NPC) => vec![Box::new(talk::Handler)],
            PacketOpcode::U8(Opcode::PLAYER_MANA) => vec![Box::new(mana::Handler)],
            PacketOpcode::U8(Opcode::QUESTS_COUNT_SYNC) => vec![Box::new(quests::Handler)],
            PacketOpcode::U8(Opcode::PLAYER_STEALTH) => vec![Box::new(stealth::Handler)],
            PacketOpcode::U8(Opcode::MINION_REST_TARGET_UPDATE) => {
                vec![Box::new(minion_rest::Handler)]
            }
            PacketOpcode::U8(Opcode::MINION_ATTACK_TARGET_UPDATE) => {
                vec![Box::new(minion_target::Handler)]
            }
            PacketOpcode::U8(Opcode::UPDATE_PLAYER_LUCK_FACTORS) => vec![Box::new(luck::Handler)],
            PacketOpcode::U8(Opcode::DEAD_PLAYER) => vec![Box::new(dead::Handler)],
            PacketOpcode::U8(Opcode::SYNC_LOADOUT) => vec![Box::new(loadout::Handler)],
            PacketOpcode::U8(Opcode::SPECTATE_PLAYER) => vec![Box::new(spectate::Handler)],
            PacketOpcode::U8(Opcode::PLAYER_PLATFORM_INFO) => vec![Box::new(platform::Handler)],
            PacketOpcode::U8(Opcode::TEAM_CHANGE | Opcode::TEAM_CHANGE_FROM_UI) => {
                vec![Box::new(team::Handler)]
            }
            _ => vec![],
        })
    }
}

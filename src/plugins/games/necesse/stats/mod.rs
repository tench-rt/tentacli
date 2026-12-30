mod achievement_update;
mod character_stats_update;
mod player_stats;
mod server_level_stats;
mod server_world_stats;
mod total_stats_update;
pub(super) mod types;

use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct StatsProcessor;

impl Processor for StatsProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match u16::try_from(opcode)? {
            Opcode::TOTAL_STATS_UPDATE => vec![Box::new(total_stats_update::Handler)],
            Opcode::PLAYER_STATS => vec![Box::new(player_stats::Handler)],
            Opcode::CHARACTER_STATS_UPDATE => vec![Box::new(character_stats_update::Handler)],
            Opcode::SERVER_LEVEL_STATS => vec![Box::new(server_level_stats::Handler)],
            Opcode::SERVER_WORLD_STATS => vec![Box::new(server_world_stats::Handler)],
            Opcode::ACHIEVEMENT_UPDATE => vec![Box::new(achievement_update::Handler)],
            _ => vec![],
        })
    }
}

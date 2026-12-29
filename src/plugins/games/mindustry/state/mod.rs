mod game_over;
mod sector_capture;
mod state_snapshot;
mod types;

pub(super) use types::items;

use crate::client::prelude::*;
use crate::plugins::games::mindustry::opcodes::Opcode;

pub(super) struct StateProcessor;

impl Processor for StateProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::STATE_SNAPSHOT) => vec![Box::new(state_snapshot::Handler)],
            PacketOpcode::U8(Opcode::GAME_OVER) => vec![Box::new(game_over::Handler)],
            PacketOpcode::U8(Opcode::SECTOR_CAPTURE) => vec![Box::new(sector_capture::Handler)],
            _ => vec![],
        })
    }
}

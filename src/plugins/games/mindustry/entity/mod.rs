//! NetClient.readSyncEntity shares a cursor across every entity in one RPC.
//! Class IDs come from EntityMapping.idMap, not from the unit content table.

mod entity_snapshot;
mod hidden_snapshot;
mod types;
mod unit_spawn;

pub(super) use types::{Player, PlayerState, read_saved_effect};

use crate::client::prelude::*;
use crate::plugins::games::mindustry::opcodes::Opcode;

pub(super) struct EntityProcessor;

impl Processor for EntityProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::ENTITY_SNAPSHOT) => vec![Box::new(entity_snapshot::Handler)],
            PacketOpcode::U8(Opcode::UNIT_SPAWN) => vec![Box::new(unit_spawn::Handler)],
            PacketOpcode::U8(Opcode::HIDDEN_SNAPSHOT) => vec![Box::new(hidden_snapshot::Handler)],
            _ => vec![],
        })
    }
}

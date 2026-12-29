mod terrain;
mod types;
mod world_data_begin;
mod world_stream;

pub(super) use terrain::Terrain;
pub(super) use types::World;
#[cfg(test)]
pub(super) use world_stream::read_entities;

use crate::client::prelude::*;
use crate::plugins::games::mindustry::opcodes::Opcode;

pub(super) struct MapProcessor;

impl Processor for MapProcessor {
    fn init(&mut self, context: &mut CtxMap) -> anyhow::Result<()> {
        context.insert(World::default());
        Ok(())
    }

    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::WORLD_DATA_BEGIN) => vec![Box::new(world_data_begin::Handler)],
            PacketOpcode::U8(Opcode::WORLD_STREAM) => vec![Box::new(world_stream::Handler)],
            _ => vec![],
        })
    }
}

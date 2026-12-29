mod stream_begin;
mod stream_chunk;
mod types;

pub(super) use types::Transfers;

use crate::client::prelude::*;
use crate::plugins::games::mindustry::opcodes::Opcode;

pub(super) struct StreamProcessor;

impl Processor for StreamProcessor {
    fn init(&mut self, context: &mut CtxMap) -> anyhow::Result<()> {
        context.insert(Transfers::default());
        Ok(())
    }

    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::STREAM_BEGIN) => vec![Box::new(stream_begin::Handler)],
            PacketOpcode::U8(Opcode::STREAM_CHUNK) => vec![Box::new(stream_chunk::Handler)],
            _ => vec![],
        })
    }
}

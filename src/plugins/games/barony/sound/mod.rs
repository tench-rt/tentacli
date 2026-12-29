mod attached;
mod global;
mod position;

use crate::client::prelude::*;
use crate::plugins::games::barony::frame;
use crate::plugins::games::barony::opcodes::Opcode;

pub(super) struct SoundProcessor;

impl Processor for SoundProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let Some(tag) = frame::tag(opcode) else {
            return Ok(vec![]);
        };
        Ok(match tag {
            Opcode::SNDP => vec![Box::new(position::Handler)],
            Opcode::SNEL => vec![Box::new(attached::Handler)],
            Opcode::SNDG | Opcode::SNDN => vec![Box::new(global::Handler)],
            _ => vec![],
        })
    }
}

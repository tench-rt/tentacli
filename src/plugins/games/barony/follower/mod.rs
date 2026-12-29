mod command;
mod health;
mod initialize;
mod recruit;
mod release;
mod summon;

use crate::client::prelude::*;
use crate::plugins::games::barony::frame;
use crate::plugins::games::barony::opcodes::Opcode;

pub(super) struct FollowerProcessor;

impl Processor for FollowerProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let Some(tag) = frame::tag(opcode) else {
            return Ok(vec![]);
        };
        Ok(match tag {
            Opcode::SUMM => vec![Box::new(summon::Handler)],
            Opcode::COMD => vec![Box::new(command::Handler)],
            Opcode::LEAD => vec![Box::new(recruit::Handler)],
            Opcode::LDEL => vec![Box::new(release::Handler)],
            Opcode::NPCI => vec![Box::new(initialize::Handler)],
            Opcode::NPCU => vec![Box::new(health::Handler)],
            _ => vec![],
        })
    }
}

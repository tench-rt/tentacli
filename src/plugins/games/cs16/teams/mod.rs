mod attributes;
mod join;
mod membership;
mod score;
mod scoreboard;
mod spectator;

pub use join::Join;

use crate::client::prelude::*;
use crate::plugins::games::cs16::opcodes::UserMessage as Opcode;

pub struct TeamProcessor;

impl Processor for TeamProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let PacketOpcode::Text(code) = opcode else {
            return Ok(vec![]);
        };
        Ok(match code.as_str() {
            Opcode::TEAM_INFO => vec![Box::new(membership::Handler)],
            Opcode::TEAM_SCORE => vec![Box::new(score::Handler)],
            Opcode::SCORE_INFO => vec![Box::new(scoreboard::Handler)],
            Opcode::SCORE_ATTRIB => vec![Box::new(attributes::Handler)],
            Opcode::SPECTATOR => vec![Box::new(spectator::Handler)],
            _ => vec![],
        })
    }
}

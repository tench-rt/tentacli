mod attached;
mod burst;
mod entity_burst;
mod focus;
mod fragment;
mod located;
mod sleep;

use crate::client::prelude::*;
use crate::plugins::games::barony::frame;
use crate::plugins::games::barony::opcodes::Opcode;

pub(super) struct ParticleProcessor;

impl Processor for ParticleProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let Some(tag) = frame::tag(opcode) else {
            return Ok(vec![]);
        };
        Ok(match tag {
            Opcode::SPPE => vec![Box::new(attached::Handler)],
            Opcode::SPPL => vec![Box::new(located::Handler)],
            Opcode::SPGB => vec![Box::new(fragment::Handler)],
            Opcode::MAGE => vec![Box::new(burst::Handler)],
            Opcode::MAGB => vec![Box::new(entity_burst::Handler)],
            Opcode::FOCI => vec![Box::new(focus::Handler)],
            Opcode::SLEZ => vec![Box::new(sleep::Handler)],
            _ => vec![],
        })
    }
}

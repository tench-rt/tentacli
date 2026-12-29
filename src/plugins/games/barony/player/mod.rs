mod attributes;
mod bounties;
mod ensemble;
mod health;
mod hunger;
mod mana;
mod party_stats;
mod proficiency;

use crate::client::prelude::*;
use crate::plugins::games::barony::frame;
use crate::plugins::games::barony::opcodes::Opcode;

pub(super) struct PlayerProcessor;

impl Processor for PlayerProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let Some(tag) = frame::tag(opcode) else {
            return Ok(vec![]);
        };
        Ok(match tag {
            Opcode::STAT => vec![Box::new(party_stats::Handler)],
            Opcode::ATTR => vec![Box::new(attributes::Handler)],
            Opcode::UPHP => vec![Box::new(health::Handler)],
            Opcode::UPMP => vec![Box::new(mana::Handler)],
            Opcode::HNGR => vec![Box::new(hunger::Handler)],
            Opcode::BNTY => vec![Box::new(bounties::Handler)],
            Opcode::SKIL => vec![Box::new(proficiency::Handler)],
            Opcode::ENSM => vec![Box::new(ensemble::Handler)],
            _ => vec![],
        })
    }
}

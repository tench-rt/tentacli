mod brass;
mod corpse;
mod damage;
mod death;

use crate::client::prelude::*;
use crate::plugins::games::cs16::opcodes::UserMessage as Opcode;

pub struct CombatProcessor;

impl Processor for CombatProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let PacketOpcode::Text(code) = opcode else {
            return Ok(vec![]);
        };
        Ok(match code.as_str() {
            Opcode::DEATH_MSG => vec![Box::new(death::Handler)],
            Opcode::BRASS => vec![Box::new(brass::Handler)],
            Opcode::CL_CORPSE => vec![Box::new(corpse::Handler)],
            Opcode::DAMAGE => vec![Box::new(damage::Handler)],
            _ => vec![],
        })
    }
}

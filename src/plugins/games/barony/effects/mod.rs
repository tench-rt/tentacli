mod entity_effects;
mod player_effects;
mod types;

use crate::client::prelude::*;
use crate::plugins::games::barony::frame;
use crate::plugins::games::barony::opcodes::Opcode;

pub(super) struct EffectProcessor;

impl Processor for EffectProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let Some(tag) = frame::tag(opcode) else {
            return Ok(vec![]);
        };
        Ok(match tag {
            Opcode::EFFE => vec![Box::new(entity_effects::Handler)],
            Opcode::UPEF => vec![Box::new(player_effects::Handler)],
            _ => vec![],
        })
    }
}

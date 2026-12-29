mod animation;
mod control_animation;
mod effect;
mod explosion;
mod hued_effect;
mod new_context_effect;
mod particle_effect;
mod types;
mod update_context_effect;

use super::processors::Inspect;
use crate::client::prelude::*;
use crate::plugins::games::uo::opcodes::Opcode;

pub(super) struct EffectProcessor;

impl Processor for EffectProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match handler(u8::try_from(opcode)?) {
            Some(handler) => vec![handler],
            None => vec![],
        })
    }
}

pub(super) fn handler(opcode: u8) -> Option<Box<dyn Inspect>> {
    Some(match opcode {
        Opcode::ANIMATION => Box::new(animation::Handler),
        Opcode::EFFECT => Box::new(effect::Handler),
        Opcode::HUED_EFFECT => Box::new(hued_effect::Handler),
        Opcode::PARTICLE_EFFECT => Box::new(particle_effect::Handler),
        Opcode::CONTROL_ANIMATION => Box::new(control_animation::Handler),
        Opcode::EXPLOSION => Box::new(explosion::Handler),
        Opcode::NEW_CONTEXT_EFFECT => Box::new(new_context_effect::Handler),
        Opcode::UPDATE_CONTEXT_EFFECT => Box::new(update_context_effect::Handler),
        _ => return None,
    })
}

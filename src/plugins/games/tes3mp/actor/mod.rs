mod ai;
mod anim_flags;
mod anim_play;
mod attack;
mod authority;
mod cast;
mod cell_change;
mod death;
mod equipment;
mod list;
mod position;
mod speech;
mod spells;
mod stats;
mod test_actor;
mod types;

use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct ActorProcessor;

impl Processor for ActorProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match u8::try_from(opcode)? {
            Opcode::ID_ACTOR_AI => vec![Box::new(ai::Handler)],
            Opcode::ID_ACTOR_ANIM_FLAGS => vec![Box::new(anim_flags::Handler)],
            Opcode::ID_ACTOR_ANIM_PLAY => vec![Box::new(anim_play::Handler)],
            Opcode::ID_ACTOR_ATTACK => vec![Box::new(attack::Handler)],
            Opcode::ID_ACTOR_AUTHORITY => vec![Box::new(authority::Handler)],
            Opcode::ID_ACTOR_CAST => vec![Box::new(cast::Handler)],
            Opcode::ID_ACTOR_CELL_CHANGE => vec![Box::new(cell_change::Handler)],
            Opcode::ID_ACTOR_DEATH => vec![Box::new(death::Handler)],
            Opcode::ID_ACTOR_EQUIPMENT => vec![Box::new(equipment::Handler)],
            Opcode::ID_ACTOR_LIST => vec![Box::new(list::Handler)],
            Opcode::ID_ACTOR_POSITION => vec![Box::new(position::Handler)],
            Opcode::ID_ACTOR_SPEECH => vec![Box::new(speech::Handler)],
            Opcode::ID_ACTOR_SPELLS_ACTIVE => vec![Box::new(spells::Handler)],
            Opcode::ID_ACTOR_STATS_DYNAMIC => vec![Box::new(stats::Handler)],
            Opcode::ID_ACTOR_TEST => vec![Box::new(test_actor::Handler)],
            _ => vec![],
        })
    }
}

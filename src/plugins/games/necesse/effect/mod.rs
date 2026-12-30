mod lifeline_event;
mod mob_buff;
mod mob_buff_remove;
mod player_buff;
mod player_buffs;
mod quartz_set_event;
mod spawn_firework;
pub(super) mod types;

use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct EffectProcessor;

impl Processor for EffectProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match u16::try_from(opcode)? {
            Opcode::PLAYER_BUFF => vec![Box::new(player_buff::Handler)],
            Opcode::PLAYER_BUFFS => vec![Box::new(player_buffs::Handler)],
            Opcode::MOB_BUFF => vec![Box::new(mob_buff::Handler)],
            Opcode::MOB_BUFF_REMOVE => vec![Box::new(mob_buff_remove::Handler)],
            Opcode::LIFELINE_EVENT => vec![Box::new(lifeline_event::Handler)],
            Opcode::QUARTZ_SET_EVENT => vec![Box::new(quartz_set_event::Handler)],
            Opcode::SPAWN_FIREWORK => vec![Box::new(spawn_firework::Handler)],
            _ => vec![],
        })
    }
}

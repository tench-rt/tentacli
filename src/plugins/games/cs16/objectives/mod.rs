mod bomb_position;
mod clear_bomb;
mod hostage;
mod hostage_removed;
mod types;

pub(super) use types::Hostage;

use crate::client::prelude::*;
use crate::plugins::games::cs16::opcodes::UserMessage as Opcode;

pub struct ObjectiveProcessor;

impl Processor for ObjectiveProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let PacketOpcode::Text(code) = opcode else {
            return Ok(vec![]);
        };
        Ok(match code.as_str() {
            Opcode::BOMB_DROP => vec![Box::new(bomb_position::Handler)],
            Opcode::BOMB_PICKUP => vec![Box::new(clear_bomb::Handler)],
            Opcode::HOSTAGE_POS => vec![Box::new(hostage::Handler)],
            Opcode::HOSTAGE_K => vec![Box::new(hostage_removed::Handler)],
            _ => vec![],
        })
    }
}

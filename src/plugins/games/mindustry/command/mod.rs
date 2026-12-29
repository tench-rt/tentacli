mod command_building;
mod command_units;
mod set_unit_command;
mod set_unit_stance;

use crate::client::prelude::*;
use crate::plugins::games::mindustry::opcodes::Opcode;

pub(super) struct CommandProcessor;

impl Processor for CommandProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::COMMAND_BUILDING) => vec![Box::new(command_building::Handler)],
            PacketOpcode::U8(Opcode::COMMAND_UNITS) => vec![Box::new(command_units::Handler)],
            PacketOpcode::U8(Opcode::SET_UNIT_COMMAND) => vec![Box::new(set_unit_command::Handler)],
            PacketOpcode::U8(Opcode::SET_UNIT_STANCE) => vec![Box::new(set_unit_stance::Handler)],
            _ => vec![],
        })
    }
}

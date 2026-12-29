mod enable_invalid_map;
mod game_time;
mod global_light;
mod invalid_map;
mod personal_light;
mod season;
mod server_change;
mod weather;

use super::processors::Inspect;
use crate::client::prelude::*;
use crate::plugins::games::uo::opcodes::Opcode;

pub(super) struct EnvironmentProcessor;

impl Processor for EnvironmentProcessor {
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
        Opcode::GAME_TIME => Box::new(game_time::Handler),
        Opcode::SEASON => Box::new(season::Handler),
        Opcode::GLOBAL_LIGHT => Box::new(global_light::Handler),
        Opcode::PERSONAL_LIGHT => Box::new(personal_light::Handler),
        Opcode::SERVER_CHANGE => Box::new(server_change::Handler),
        Opcode::ENABLE_INVALID_MAP => Box::new(enable_invalid_map::Handler),
        Opcode::WEATHER => Box::new(weather::Handler),
        Opcode::INVALID_MAP => Box::new(invalid_map::Handler),
        _ => return None,
    })
}

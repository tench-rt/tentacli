mod collision;
mod destinations;
mod dynamic;
mod kills;
mod map;
mod region_authority;
mod reset;
mod script_global;
mod script_settings;
mod time;
mod weather;

use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct WorldStateProcessor;

impl Processor for WorldStateProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match u8::try_from(opcode)? {
            Opcode::ID_WORLD_COLLISION_OVERRIDE => vec![Box::new(collision::Handler)],
            Opcode::ID_WORLD_DESTINATION_OVERRIDE => vec![Box::new(destinations::Handler)],
            Opcode::ID_RECORD_DYNAMIC => vec![Box::new(dynamic::Handler)],
            Opcode::ID_WORLD_KILL_COUNT => vec![Box::new(kills::Handler)],
            Opcode::ID_WORLD_MAP => vec![Box::new(map::Handler)],
            Opcode::ID_WORLD_REGION_AUTHORITY => vec![Box::new(region_authority::Handler)],
            Opcode::ID_CELL_RESET => vec![Box::new(reset::Handler)],
            Opcode::ID_CLIENT_SCRIPT_GLOBAL => vec![Box::new(script_global::Handler)],
            Opcode::ID_CLIENT_SCRIPT_SETTINGS => vec![Box::new(script_settings::Handler)],
            Opcode::ID_WORLD_TIME => vec![Box::new(time::Handler)],
            Opcode::ID_WORLD_WEATHER => vec![Box::new(weather::Handler)],
            _ => vec![],
        })
    }
}

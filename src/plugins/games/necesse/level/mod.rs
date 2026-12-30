mod data;
mod gnd_data;
mod layer_data;
mod player_loaded_regions;
mod region_data;
mod regions_data;
pub(super) mod types;
mod unload_region;
mod unload_regions;

use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct LevelProcessor;

impl Processor for LevelProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match u16::try_from(opcode)? {
            Opcode::LEVEL_DATA => vec![Box::new(data::Handler)],
            Opcode::UNLOAD_REGION => vec![Box::new(unload_region::Handler)],
            Opcode::UNLOAD_REGIONS => vec![Box::new(unload_regions::Handler)],
            Opcode::REGION_DATA => vec![Box::new(region_data::Handler)],
            Opcode::REGIONS_DATA => vec![Box::new(regions_data::Handler)],
            Opcode::LEVEL_GND_DATA => vec![Box::new(gnd_data::Handler)],
            Opcode::LEVEL_LAYER_DATA => vec![Box::new(layer_data::Handler)],
            Opcode::PLAYER_LOADED_REGIONS => vec![Box::new(player_loaded_regions::Handler)],
            _ => vec![],
        })
    }
}

mod custom_house;
mod display_map;
mod display_map_with_facet;
mod map_data;
mod multi_placement;
mod quest_arrow;
mod remove_waypoint;
mod ship;
mod update_multi_data;
mod waypoint;

use super::processors::Inspect;
use crate::client::prelude::*;
use crate::plugins::games::uo::opcodes::Opcode;

pub(super) struct MapProcessor;

impl Processor for MapProcessor {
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
        Opcode::REMOVE_WAYPOINT => Box::new(remove_waypoint::Handler),
        Opcode::DISPLAY_MAP => Box::new(display_map::Handler),
        Opcode::MAP_DISPLAY => Box::new(display_map_with_facet::Handler),
        Opcode::MULTI_PLACEMENT => Box::new(multi_placement::Handler),
        Opcode::QUEST_ARROW => Box::new(quest_arrow::Handler),
        Opcode::CUSTOM_HOUSE => Box::new(custom_house::Handler),
        Opcode::WAYPOINT => Box::new(waypoint::Handler),
        Opcode::MAP_DATA => Box::new(map_data::Handler),
        Opcode::SHIP => Box::new(ship::Handler),
        Opcode::UPDATE_MULTI_DATA => Box::new(update_multi_data::Handler),
        _ => return None,
    })
}

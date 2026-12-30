mod add_death_location;
mod add_map_marker;
mod change_world_time;
mod data;
mod event;
mod fishing_status;
mod level_event;
mod level_event_action;
mod level_event_over;
mod map_data;
mod place_preset;
mod redo_client_preset;
mod settings;
mod start_credits;
mod undo_client_preset;

use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct WorldProcessor;

impl Processor for WorldProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match u16::try_from(opcode)? {
            Opcode::SETTINGS => vec![Box::new(settings::Handler)],
            Opcode::WORLD_DATA => vec![Box::new(data::Handler)],
            Opcode::CHANGE_WORLD_TIME => vec![Box::new(change_world_time::Handler)],
            Opcode::LEVEL_EVENT => vec![Box::new(level_event::Handler)],
            Opcode::LEVEL_EVENT_ACTION => vec![Box::new(level_event_action::Handler)],
            Opcode::LEVEL_EVENT_OVER => vec![Box::new(level_event_over::Handler)],
            Opcode::WORLD_EVENT => vec![Box::new(event::Handler)],
            Opcode::MAP_DATA => vec![Box::new(map_data::Handler)],
            Opcode::ADD_DEATH_LOCATION => vec![Box::new(add_death_location::Handler)],
            Opcode::ADD_MAP_MARKER => vec![Box::new(add_map_marker::Handler)],
            Opcode::START_CREDITS => vec![Box::new(start_credits::Handler)],
            Opcode::FISHING_STATUS => vec![Box::new(fishing_status::Handler)],
            Opcode::PLACE_PRESET => vec![Box::new(place_preset::Handler)],
            Opcode::UNDO_CLIENT_PRESET => vec![Box::new(undo_client_preset::Handler)],
            Opcode::REDO_CLIENT_PRESET => vec![Box::new(redo_client_preset::Handler)],
            _ => vec![],
        })
    }
}

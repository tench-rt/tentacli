mod admin_request;
mod building_control_select;
mod client_plan_snapshot;
mod client_plan_snapshot_received;
mod debug_status_client;
mod player_disconnect;
mod player_spawn;
mod set_camera_position;
mod set_player_team_editor;
mod set_position;
mod tile_tap;
mod trace_info;
mod types;
mod unit_building_control_select;
mod unit_clear;
mod unit_control;

use crate::client::prelude::*;
use crate::plugins::games::mindustry::opcodes::Opcode;

pub(super) struct PlayerProcessor;

impl Processor for PlayerProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::PLAYER_SPAWN) => vec![Box::new(player_spawn::Handler)],
            PacketOpcode::U8(Opcode::PLAYER_DISCONNECT) => {
                vec![Box::new(player_disconnect::Handler)]
            }
            PacketOpcode::U8(Opcode::TRACE_INFO) => vec![Box::new(trace_info::Handler)],
            PacketOpcode::U8(Opcode::ADMIN_REQUEST) => vec![Box::new(admin_request::Handler)],
            PacketOpcode::U8(Opcode::UNIT_CONTROL) => vec![Box::new(unit_control::Handler)],
            PacketOpcode::U8(Opcode::UNIT_CLEAR) => vec![Box::new(unit_clear::Handler)],
            PacketOpcode::U8(Opcode::SET_PLAYER_TEAM_EDITOR) => {
                vec![Box::new(set_player_team_editor::Handler)]
            }
            PacketOpcode::U8(Opcode::BUILDING_CONTROL_SELECT) => {
                vec![Box::new(building_control_select::Handler)]
            }
            PacketOpcode::U8(Opcode::TILE_TAP) => vec![Box::new(tile_tap::Handler)],
            PacketOpcode::U8(Opcode::UNIT_BUILDING_CONTROL_SELECT) => {
                vec![Box::new(unit_building_control_select::Handler)]
            }
            PacketOpcode::U8(Opcode::SET_POSITION) => vec![Box::new(set_position::Handler)],
            PacketOpcode::U8(Opcode::SET_CAMERA_POSITION) => {
                vec![Box::new(set_camera_position::Handler)]
            }
            PacketOpcode::U8(Opcode::CLIENT_PLAN_SNAPSHOT_RECEIVED) => {
                vec![Box::new(client_plan_snapshot_received::Handler)]
            }
            PacketOpcode::U8(Opcode::CLIENT_PLAN_SNAPSHOT) => {
                vec![Box::new(client_plan_snapshot::Handler)]
            }
            PacketOpcode::U8(Opcode::DEBUG_STATUS_CLIENT)
            | PacketOpcode::U8(Opcode::DEBUG_STATUS_CLIENT_UNRELIABLE) => {
                vec![Box::new(debug_status_client::Handler)]
            }
            _ => vec![],
        })
    }
}

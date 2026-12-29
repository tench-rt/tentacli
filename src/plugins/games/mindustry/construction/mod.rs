mod assembler_drone_spawned;
mod assembler_unit_spawned;
mod auto_door_toggle;
mod begin_break;
mod begin_place;
mod delete_plans;
mod fill_tile_blocks;
mod fill_tile_floors;
mod fill_tile_overlays;
mod landing_pad_landed;
mod remove_queue_block;
mod rotate_block;
mod set_floor;
mod set_map_area;
mod set_overlay;
mod set_tile_floors;
mod set_tile_overlays;
mod terrain;
mod types;
mod unit_block_spawn;
mod unit_tether_block_spawned;

use crate::client::prelude::*;
use crate::plugins::games::mindustry::opcodes::Opcode;

pub(super) struct ConstructionProcessor;

impl Processor for ConstructionProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::BEGIN_PLACE) => vec![Box::new(begin_place::Handler)],
            PacketOpcode::U8(Opcode::BEGIN_BREAK) => vec![Box::new(begin_break::Handler)],
            PacketOpcode::U8(Opcode::ROTATE_BLOCK) => vec![Box::new(rotate_block::Handler)],
            PacketOpcode::U8(Opcode::AUTO_DOOR_TOGGLE) => vec![Box::new(auto_door_toggle::Handler)],
            PacketOpcode::U8(Opcode::DELETE_PLANS) => vec![Box::new(delete_plans::Handler)],
            PacketOpcode::U8(Opcode::REMOVE_QUEUE_BLOCK) => {
                vec![Box::new(remove_queue_block::Handler)]
            }
            PacketOpcode::U8(Opcode::ASSEMBLER_UNIT_SPAWNED) => {
                vec![Box::new(assembler_unit_spawned::Handler)]
            }
            PacketOpcode::U8(Opcode::LANDING_PAD_LANDED) => {
                vec![Box::new(landing_pad_landed::Handler)]
            }
            PacketOpcode::U8(Opcode::UNIT_BLOCK_SPAWN) => vec![Box::new(unit_block_spawn::Handler)],
            PacketOpcode::U8(Opcode::ASSEMBLER_DRONE_SPAWNED) => {
                vec![Box::new(assembler_drone_spawned::Handler)]
            }
            PacketOpcode::U8(Opcode::UNIT_TETHER_BLOCK_SPAWNED) => {
                vec![Box::new(unit_tether_block_spawned::Handler)]
            }
            PacketOpcode::U8(Opcode::FILL_TILE_BLOCKS) => vec![Box::new(fill_tile_blocks::Handler)],
            PacketOpcode::U8(Opcode::SET_FLOOR) => vec![Box::new(set_floor::Handler)],
            PacketOpcode::U8(Opcode::SET_OVERLAY) => vec![Box::new(set_overlay::Handler)],
            PacketOpcode::U8(Opcode::FILL_TILE_FLOORS) => vec![Box::new(fill_tile_floors::Handler)],
            PacketOpcode::U8(Opcode::FILL_TILE_OVERLAYS) => {
                vec![Box::new(fill_tile_overlays::Handler)]
            }
            PacketOpcode::U8(Opcode::SET_TILE_FLOORS) => vec![Box::new(set_tile_floors::Handler)],
            PacketOpcode::U8(Opcode::SET_TILE_OVERLAYS) => {
                vec![Box::new(set_tile_overlays::Handler)]
            }
            PacketOpcode::U8(Opcode::SET_MAP_AREA) => vec![Box::new(set_map_area::Handler)],
            _ => vec![],
        })
    }
}

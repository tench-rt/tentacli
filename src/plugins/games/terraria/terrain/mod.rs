mod animation;
mod area;
mod door;
mod extra_spawn;
mod frame_section;
mod liquid;
mod liquids;
mod lock;
mod manipulation;
mod paint_tile;
mod paint_wall;
mod pick;
mod place_object;
mod pylon;
mod request_section;
mod section;
mod types;
mod wall_scan;
mod world_data;

pub(super) use types::WorldStatus;

use crate::client::prelude::*;
use crate::plugins::games::terraria::opcodes::{Module, Opcode};

pub(super) struct TerrainProcessor;

impl Processor for TerrainProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::WORLD_DATA) => vec![Box::new(world_data::Handler)],
            PacketOpcode::U8(Opcode::TILE_SECTION) => vec![Box::new(section::Handler)],
            PacketOpcode::U8(Opcode::TILE_FRAME_SECTION) => vec![Box::new(frame_section::Handler)],
            PacketOpcode::U8(Opcode::TILE_MANIPULATION) => vec![Box::new(manipulation::Handler)],
            PacketOpcode::U8(Opcode::TOGGLE_DOOR_STATE) => vec![Box::new(door::Handler)],
            PacketOpcode::U8(Opcode::AREA_TILE_CHANGE) => vec![Box::new(area::Handler)],
            PacketOpcode::U8(Opcode::LIQUID_UPDATE) => vec![Box::new(liquid::Handler)],
            PacketOpcode::U8(Opcode::LOCK_AND_UNLOCK) => vec![Box::new(lock::Handler)],
            PacketOpcode::U8(Opcode::SYNC_TILE_PAINT_OR_COATING) => {
                vec![Box::new(paint_tile::Handler)]
            }
            PacketOpcode::U8(Opcode::SYNC_WALL_PAINT_OR_COATING) => {
                vec![Box::new(paint_wall::Handler)]
            }
            PacketOpcode::U8(Opcode::TEMPORARY_ANIMATION) => vec![Box::new(animation::Handler)],
            PacketOpcode::U8(Opcode::PLACE_OBJECT) => vec![Box::new(place_object::Handler)],
            PacketOpcode::U8(Opcode::SYNC_TILE_PICKING) => vec![Box::new(pick::Handler)],
            PacketOpcode::U8(Opcode::EXTRA_SPAWN_SECTION_LOADED) => {
                vec![Box::new(extra_spawn::Handler)]
            }
            PacketOpcode::U8(Opcode::REQUEST_SECTION) => vec![Box::new(request_section::Handler)],
            PacketOpcode::U32(Module::NET_LIQUID) => vec![Box::new(liquids::Handler)],
            PacketOpcode::U32(Module::NET_PYLON) => vec![Box::new(pylon::Handler)],
            PacketOpcode::U32(Module::NET_WALL_SCAN) => vec![Box::new(wall_scan::Handler)],
            _ => vec![],
        })
    }
}

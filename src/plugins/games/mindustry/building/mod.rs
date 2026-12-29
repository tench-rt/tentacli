mod block_snapshot;
mod buffer;
mod build_destroyed;
mod build_health_update;
mod changes;
mod construct_finish;
mod deconstruct_finish;
mod remove_tile;
mod request_block_snapshot;
mod set_team;
mod set_teams;
mod set_tile;
mod set_tile_blocks;
mod tile_config;
mod types;

pub(super) use changes::tile_change;
pub(super) use request_block_snapshot::Requests;
pub(super) use types::{is_core, is_logistics, read_base, read_extra};

use crate::client::prelude::*;
use crate::plugins::games::mindustry::opcodes::Opcode;

pub(super) struct BuildingProcessor;

impl Processor for BuildingProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::BLOCK_SNAPSHOT) => vec![Box::new(block_snapshot::Handler)],
            PacketOpcode::U8(Opcode::BUILD_HEALTH_UPDATE) => {
                vec![Box::new(build_health_update::Handler)]
            }
            PacketOpcode::U8(Opcode::SET_TILE_BLOCKS) => vec![Box::new(set_tile_blocks::Handler)],
            PacketOpcode::U8(Opcode::SET_TEAMS) => vec![Box::new(set_teams::Handler)],
            PacketOpcode::U8(Opcode::SET_TILE) => vec![Box::new(set_tile::Handler)],
            PacketOpcode::U8(Opcode::TILE_CONFIG) => vec![Box::new(tile_config::Handler)],
            PacketOpcode::U8(Opcode::CONSTRUCT_FINISH) => vec![Box::new(construct_finish::Handler)],
            PacketOpcode::U8(Opcode::DECONSTRUCT_FINISH) => {
                vec![Box::new(deconstruct_finish::Handler)]
            }
            PacketOpcode::U8(Opcode::BUILD_DESTROYED) => vec![Box::new(build_destroyed::Handler)],
            PacketOpcode::U8(Opcode::REMOVE_TILE) => vec![Box::new(remove_tile::Handler)],
            PacketOpcode::U8(Opcode::SET_TEAM) => vec![Box::new(set_team::Handler)],
            _ => vec![],
        })
    }
}

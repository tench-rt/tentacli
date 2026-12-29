mod anchor;
mod display_doll;
mod display_jar;
mod food_platter;
mod hat_rack;
mod interaction;
mod item_frame;
mod placement;
mod sharing;
mod types;
mod weapons_rack;

pub(super) use types::read_entity;

use crate::client::prelude::*;
use crate::plugins::games::terraria::opcodes::Opcode;

pub(super) struct FurnitureProcessor;

impl Processor for FurnitureProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::TILE_ENTITY_SHARING) => vec![Box::new(sharing::Handler)],
            PacketOpcode::U8(Opcode::TILE_ENTITY_PLACEMENT) => vec![Box::new(placement::Handler)],
            PacketOpcode::U8(Opcode::ITEM_FRAME_TRY_PLACING) => vec![Box::new(item_frame::Handler)],
            PacketOpcode::U8(Opcode::DISPLAY_DOLL_ITEM) => vec![Box::new(display_doll::Handler)],
            PacketOpcode::U8(Opcode::REQUEST_TILE_ENTITY_INTERACTION) => {
                vec![Box::new(interaction::Handler)]
            }
            PacketOpcode::U8(Opcode::WEAPONS_RACK_TRY_PLACING) => {
                vec![Box::new(weapons_rack::Handler)]
            }
            PacketOpcode::U8(Opcode::HAT_RACK_ITEM) => vec![Box::new(hat_rack::Handler)],
            PacketOpcode::U8(Opcode::FOOD_PLATTER_TRY_PLACING) => {
                vec![Box::new(food_platter::Handler)]
            }
            PacketOpcode::U8(Opcode::DEAD_CELLS_DISPLAY_JAR_TRY_PLACING) => {
                vec![Box::new(display_jar::Handler)]
            }
            PacketOpcode::U8(Opcode::LEASHED_ENTITY_ANCHOR_PLACE_ITEM) => {
                vec![Box::new(anchor::Handler)]
            }
            _ => vec![],
        })
    }
}

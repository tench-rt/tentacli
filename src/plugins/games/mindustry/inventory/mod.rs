mod clear_items;
mod clear_liquids;
mod drop_item;
mod request_item;
pub(super) mod resources;
mod set_item;
mod set_items;
mod set_liquid;
mod set_liquids;
mod set_tile_items;
mod set_tile_liquids;
mod stacks;
mod take_items;
mod transfer_inventory;
mod transfer_item_effect;
mod transfer_item_to;
mod transfer_item_to_unit;
mod types;

use crate::client::prelude::*;
use crate::plugins::games::mindustry::opcodes::Opcode;

pub(super) struct InventoryProcessor;

impl Processor for InventoryProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::SET_ITEM) => vec![Box::new(set_item::Handler)],
            PacketOpcode::U8(Opcode::SET_LIQUID) => vec![Box::new(set_liquid::Handler)],
            PacketOpcode::U8(Opcode::CLEAR_ITEMS) => vec![Box::new(clear_items::Handler)],
            PacketOpcode::U8(Opcode::CLEAR_LIQUIDS) => vec![Box::new(clear_liquids::Handler)],
            PacketOpcode::U8(Opcode::SET_ITEMS) => vec![Box::new(set_items::Handler)],
            PacketOpcode::U8(Opcode::SET_LIQUIDS) => vec![Box::new(set_liquids::Handler)],
            PacketOpcode::U8(Opcode::SET_TILE_ITEMS) => vec![Box::new(set_tile_items::Handler)],
            PacketOpcode::U8(Opcode::SET_TILE_LIQUIDS) => vec![Box::new(set_tile_liquids::Handler)],
            PacketOpcode::U8(Opcode::DROP_ITEM) => vec![Box::new(drop_item::Handler)],
            PacketOpcode::U8(Opcode::TAKE_ITEMS) => vec![Box::new(take_items::Handler)],
            PacketOpcode::U8(Opcode::TRANSFER_ITEM_TO) => vec![Box::new(transfer_item_to::Handler)],
            PacketOpcode::U8(Opcode::TRANSFER_ITEM_TO_UNIT) => {
                vec![Box::new(transfer_item_to_unit::Handler)]
            }
            PacketOpcode::U8(Opcode::TRANSFER_ITEM_EFFECT) => {
                vec![Box::new(transfer_item_effect::Handler)]
            }
            PacketOpcode::U8(Opcode::TRANSFER_INVENTORY) => {
                vec![Box::new(transfer_inventory::Handler)]
            }
            PacketOpcode::U8(Opcode::REQUEST_ITEM) => vec![Box::new(request_item::Handler)],
            _ => vec![],
        })
    }
}

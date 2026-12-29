mod chest_index;
mod chest_item;
mod chest_name;
mod chest_size;
mod chest_update;
mod crafting;
mod equipment;
mod item_rotation;
mod merchant;
mod open_chest;
mod player_chest;
mod quick_stack;
mod shop;
mod types;

use crate::client::prelude::*;
use crate::plugins::games::terraria::opcodes::{Module, Opcode};

pub(super) struct InventoryProcessor;

impl Processor for InventoryProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::SYNC_EQUIPMENT) => vec![Box::new(equipment::Handler)],
            PacketOpcode::U8(Opcode::REQUEST_CHEST_OPEN) => vec![Box::new(open_chest::Handler)],
            PacketOpcode::U8(Opcode::SYNC_CHEST_ITEM) => vec![Box::new(chest_item::Handler)],
            PacketOpcode::U8(Opcode::SYNC_PLAYER_CHEST) => vec![Box::new(player_chest::Handler)],
            PacketOpcode::U8(Opcode::CHEST_UPDATES) => vec![Box::new(chest_update::Handler)],
            PacketOpcode::U8(Opcode::ITEM_ROTATION_AND_ANIMATION) => {
                vec![Box::new(item_rotation::Handler)]
            }
            PacketOpcode::U8(Opcode::CHEST_NAME) => vec![Box::new(chest_name::Handler)],
            PacketOpcode::U8(Opcode::TRAVEL_MERCHANT_ITEMS) => vec![Box::new(merchant::Handler)],
            PacketOpcode::U8(Opcode::SYNC_PLAYER_CHEST_INDEX) => {
                vec![Box::new(chest_index::Handler)]
            }
            PacketOpcode::U8(Opcode::QUICK_STACK_CHESTS) => vec![Box::new(quick_stack::Handler)],
            PacketOpcode::U8(Opcode::SHOP_OVERRIDE) => vec![Box::new(shop::Handler)],
            PacketOpcode::U8(Opcode::SYNC_CHEST_SIZE) => vec![Box::new(chest_size::Handler)],
            PacketOpcode::U32(Module::NET_CRAFTING) => vec![Box::new(crafting::Handler)],
            _ => vec![],
        })
    }
}

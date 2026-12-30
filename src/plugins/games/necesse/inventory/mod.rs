mod craft_action;
mod mob_inventory;
mod mob_inventory_update;
mod oe_inventory_update;
mod player_inventory;
mod player_inventory_action;
mod player_inventory_part;
mod player_inventory_set_proxy;
mod player_inventory_slot;
mod player_place_item;
mod show_pickup_text;
pub(super) mod types;
mod update_total_item_sets;
mod update_trinket_slots;

use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct InventoryProcessor;

impl Processor for InventoryProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match u16::try_from(opcode)? {
            Opcode::PLAYER_INVENTORY => vec![Box::new(player_inventory::Handler)],
            Opcode::PLAYER_INVENTORY_PART => vec![Box::new(player_inventory_part::Handler)],
            Opcode::PLAYER_INVENTORY_SLOT => vec![Box::new(player_inventory_slot::Handler)],
            Opcode::PLAYER_INVENTORY_SET_PROXY => {
                vec![Box::new(player_inventory_set_proxy::Handler)]
            }
            Opcode::SHOW_PICKUP_TEXT => vec![Box::new(show_pickup_text::Handler)],
            Opcode::PLAYER_PLACE_ITEM => vec![Box::new(player_place_item::Handler)],
            Opcode::PLAYER_INVENTORY_ACTION => vec![Box::new(player_inventory_action::Handler)],
            Opcode::CRAFT_ACTION => vec![Box::new(craft_action::Handler)],
            Opcode::UPDATE_TRINKET_SLOTS => vec![Box::new(update_trinket_slots::Handler)],
            Opcode::UPDATE_TOTAL_ITEM_SETS => vec![Box::new(update_total_item_sets::Handler)],
            Opcode::MOB_INVENTORY => vec![Box::new(mob_inventory::Handler)],
            Opcode::MOB_INVENTORY_UPDATE => vec![Box::new(mob_inventory_update::Handler)],
            Opcode::OE_INVENTORY_UPDATE => vec![Box::new(oe_inventory_update::Handler)],
            _ => vec![],
        })
    }
}

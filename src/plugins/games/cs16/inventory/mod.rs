mod ammo;
mod ammo_pickup;
mod armor;
mod armor_type;
mod current_weapon;
mod equipment;
mod funds;
mod item_pickup;
mod night_vision;
mod reload;
mod weapon_pickup;
mod weapon_type;

use crate::client::prelude::*;
use crate::plugins::games::cs16::opcodes::UserMessage as Opcode;

pub struct InventoryProcessor;

impl Processor for InventoryProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let PacketOpcode::Text(code) = opcode else {
            return Ok(vec![]);
        };
        Ok(match code.as_str() {
            Opcode::WEAPON_LIST => vec![Box::new(weapon_type::Handler)],
            Opcode::CUR_WEAPON => vec![Box::new(current_weapon::Handler)],
            Opcode::AMMO_X => vec![Box::new(ammo::Handler)],
            Opcode::AMMO_PICKUP => vec![Box::new(ammo_pickup::Handler)],
            Opcode::WEAP_PICKUP => vec![Box::new(weapon_pickup::Handler)],
            Opcode::ITEM_PICKUP => vec![Box::new(item_pickup::Handler)],
            Opcode::MONEY => vec![Box::new(funds::Handler)],
            Opcode::ARMOR_TYPE => vec![Box::new(armor_type::Handler)],
            Opcode::ITEM_STATUS => vec![Box::new(equipment::Handler)],
            Opcode::NVGTOGGLE => vec![Box::new(night_vision::Handler)],
            Opcode::BATTERY => vec![Box::new(armor::Handler)],
            Opcode::RELOAD_SOUND => vec![Box::new(reload::Handler)],
            _ => vec![],
        })
    }
}

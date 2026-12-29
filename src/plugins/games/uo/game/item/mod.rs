mod container_contents;
mod container_item;
mod corpse_equipment;
mod drop_accepted;
mod drop_failed;
mod dye;
mod equip_item;
mod lift_reject;
mod object_properties;
mod open_container;
mod property_list_info;
mod remove_object;
mod types;
mod world_item;
mod world_item_sa;

use super::processors::Inspect;
use crate::client::prelude::*;
use crate::plugins::games::uo::opcodes::Opcode;

pub(super) struct ItemProcessor;

impl Processor for ItemProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match handler(u8::try_from(opcode)?) {
            Some(handler) => vec![handler],
            None => vec![],
        })
    }
}

pub(super) fn handler(opcode: u8) -> Option<Box<dyn Inspect>> {
    Some(match opcode {
        Opcode::WORLD_ITEM_SA => Box::new(world_item_sa::Handler),
        Opcode::EQUIP_ITEM => Box::new(equip_item::Handler),
        Opcode::PROPERTY_LIST_INFO => Box::new(property_list_info::Handler),
        Opcode::REMOVE_OBJECT => Box::new(remove_object::Handler),
        Opcode::CONTAINER_ITEM => Box::new(container_item::Handler),
        Opcode::CONTAINER_CONTENTS => Box::new(container_contents::Handler),
        Opcode::WORLD_ITEM => Box::new(world_item::Handler),
        Opcode::OPEN_CONTAINER => Box::new(open_container::Handler),
        Opcode::DROP_FAILED => Box::new(drop_failed::Handler),
        Opcode::LIFT_REJECT => Box::new(lift_reject::Handler),
        Opcode::DROP_ACCEPTED => Box::new(drop_accepted::Handler),
        Opcode::CORPSE_EQUIPMENT => Box::new(corpse_equipment::Handler),
        Opcode::OBJECT_PROPERTIES => Box::new(object_properties::Handler),
        Opcode::DYE => Box::new(dye::Handler),
        _ => return None,
    })
}

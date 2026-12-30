mod pickup_entity_pickup;
mod pickup_entity_target;
pub(super) mod pickup_item_entity_pickup;
mod remove_pickup_entity;
pub(super) mod spawn_pickup_entity;
pub(super) mod types;

use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct ItemProcessor;

impl Processor for ItemProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match u16::try_from(opcode)? {
            Opcode::SPAWN_PICKUP_ENTITY => vec![Box::new(spawn_pickup_entity::Handler)],
            Opcode::REMOVE_PICKUP_ENTITY => vec![Box::new(remove_pickup_entity::Handler)],
            Opcode::PICKUP_ENTITY_PICKUP => vec![Box::new(pickup_entity_pickup::Handler)],
            Opcode::PICKUP_ITEM_ENTITY_PICKUP => vec![Box::new(pickup_item_entity_pickup::Handler)],
            Opcode::PICKUP_ENTITY_TARGET => vec![Box::new(pickup_entity_target::Handler)],
            _ => vec![],
        })
    }
}

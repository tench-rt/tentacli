mod close_container;
mod custom_action;
mod event;
mod open_container;
mod shop_container_update;

use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct ContainerProcessor;

impl Processor for ContainerProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match u16::try_from(opcode)? {
            Opcode::OPEN_CONTAINER => vec![Box::new(open_container::Handler)],
            Opcode::CLOSE_CONTAINER => vec![Box::new(close_container::Handler)],
            Opcode::CONTAINER_EVENT => vec![Box::new(event::Handler)],
            Opcode::CONTAINER_CUSTOM_ACTION => vec![Box::new(custom_action::Handler)],
            Opcode::SHOP_CONTAINER_UPDATE => vec![Box::new(shop_container_update::Handler)],
            _ => vec![],
        })
    }
}

mod health_bar;
mod health_bar_update;
mod mobile_animation;
mod mobile_attributes;
mod mobile_incoming;
mod mobile_incoming_new;
mod mobile_moving;
mod mobile_moving_new;
mod mobile_name;
mod mobile_status;
mod mobile_status_change;
mod mobile_update;
mod semivisible;
mod types;
mod update_attribute;

use super::processors::Inspect;
use crate::client::prelude::*;
use crate::plugins::games::uo::opcodes::Opcode;

pub(super) struct MobileProcessor;

impl Processor for MobileProcessor {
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
        Opcode::MOBILE_UPDATE => Box::new(mobile_update::Handler),
        Opcode::MOBILE_MOVING => Box::new(mobile_moving::Handler),
        Opcode::MOBILE_STATUS => Box::new(mobile_status::Handler),
        Opcode::UPDATE_HITS | Opcode::UPDATE_MANA | Opcode::UPDATE_STAMINA => {
            Box::new(update_attribute::Handler)
        }
        Opcode::MOBILE_ATTRIBUTES => Box::new(mobile_attributes::Handler),
        Opcode::MOBILE_ANIMATION => Box::new(mobile_animation::Handler),
        Opcode::HEALTH_BAR => Box::new(health_bar::Handler),
        Opcode::MOBILE_INCOMING => Box::new(mobile_incoming::Handler),
        Opcode::HEALTH_BAR_UPDATE => Box::new(health_bar_update::Handler),
        Opcode::MOBILE_NAME => Box::new(mobile_name::Handler),
        Opcode::SEMIVISIBLE => Box::new(semivisible::Handler),
        Opcode::MOBILE_MOVING_NEW => Box::new(mobile_moving_new::Handler),
        Opcode::MOBILE_INCOMING_NEW => Box::new(mobile_incoming_new::Handler),
        Opcode::MOBILE_STATUS_CHANGE => Box::new(mobile_status_change::Handler),
        _ => return None,
    })
}

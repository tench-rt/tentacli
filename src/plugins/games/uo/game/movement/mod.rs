mod boat_movement;
mod drag_animation;
mod follow;
mod move_ack;
mod move_player;
mod move_reject;
mod pathfind;
mod view_range;

use super::processors::Inspect;
use crate::client::prelude::*;
use crate::plugins::games::uo::opcodes::Opcode;

pub(super) struct MovementProcessor;

impl Processor for MovementProcessor {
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
        Opcode::MOVE_REJECT => Box::new(move_reject::Handler),
        Opcode::MOVE_ACK => Box::new(move_ack::Handler),
        Opcode::DRAG_ANIMATION => Box::new(drag_animation::Handler),
        Opcode::PATHFIND => Box::new(pathfind::Handler),
        Opcode::MOVE_PLAYER => Box::new(move_player::Handler),
        Opcode::BOAT_MOVEMENT => Box::new(boat_movement::Handler),
        Opcode::FOLLOW => Box::new(follow::Handler),
        Opcode::VIEW_RANGE => Box::new(view_range::Handler),
        _ => return None,
    })
}

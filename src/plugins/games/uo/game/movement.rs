use crate::plugins::games::uo::opcodes::Opcode;
use crate::plugins::games::uo::protocol::{self, items, layout};

use super::processors::Decode;

pub(super) fn handler(opcode: u8) -> Option<Decode> {
    Some(Decode(match opcode {
        Opcode::MOVE_REJECT => layout!(sequence: u8, x: u16, y: u16, direction: u8, z: i8),
        Opcode::MOVE_ACK => layout!(sequence: u8, notoriety: u8),
        Opcode::DRAG_ANIMATION => layout!(
            graphic: u16,
            offset: i8,
            hue: u16,
            amount: u16,
            source: u32,
            source_x: u16,
            source_y: u16,
            source_z: i8,
            target: u32,
            target_x: u16,
            target_y: u16,
            target_z: i8
        ),
        Opcode::PATHFIND => layout!(x: u16, y: u16, z: i16),
        Opcode::MOVE_PLAYER => layout!(direction: u8),
        Opcode::BOAT_MOVEMENT => |packet, _| protocol::read(packet, |f, _| items::boat(f)),
        Opcode::FOLLOW | Opcode::VIEW_RANGE => protocol::inspect,
        _ => return None,
    }))
}

use crate::plugins::games::uo::opcodes::Opcode;
use crate::plugins::games::uo::protocol::{self, layout};

use super::processors::Decode;

pub(super) fn handler(opcode: u8) -> Option<Decode> {
    Some(Decode(match opcode {
        Opcode::HELP_QUEUE_REQUEST => layout!(
            queue_header: u32,
            id: u32,
            customer: u32,
            serial: u32,
            flags: mask(4, &[]),
            reserved: u16,
            region: text16,
            call_seconds: u32,
            map: u16,
            x: i32,
            y: i32,
            z: i32,
            volume: i32,
            rank: i32,
            reference: i32,
            kind: u32
        ),
        Opcode::HELP_QUEUE_COUNT => layout!(reserved: u16, count: u32),
        Opcode::REQUEST_ASSISTANCE | Opcode::GM_SINGLE => protocol::inspect,
        _ => return None,
    }))
}

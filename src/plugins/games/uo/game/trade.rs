use crate::plugins::games::uo::opcodes::Opcode;
use crate::plugins::games::uo::protocol::{self, items};

use super::processors::Decode;

pub(super) fn handler(opcode: u8) -> Option<Decode> {
    Some(Decode(match opcode {
        Opcode::VENDOR_BUY | Opcode::BUY_LIST | Opcode::SELL_LIST => {
            |packet, _| protocol::read(packet, items::vendor)
        }
        Opcode::TRADE => protocol::inspect,
        _ => return None,
    }))
}

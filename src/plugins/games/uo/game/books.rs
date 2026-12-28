use crate::plugins::games::uo::{opcodes::Opcode, protocol};

use super::processors::Decode;

pub(super) fn handler(opcode: u8) -> Option<Decode> {
    match opcode {
        Opcode::BOOK_DATA
        | Opcode::OPEN_BOOK
        | Opcode::OPEN_BOOK_NEW
        | Opcode::BULLETIN_BOARD
        | Opcode::BOARD_HEADER
        | Opcode::BOARD_MESSAGE
        | Opcode::BOARD_POST => Some(Decode(protocol::inspect)),
        _ => None,
    }
}

mod board_header;
mod board_message;
mod board_post;
mod book_data;
mod bulletin_board;
mod open_book;
mod open_book_new;

use super::processors::Inspect;
use crate::client::prelude::*;
use crate::plugins::games::uo::opcodes::Opcode;

pub(super) struct BookProcessor;

impl Processor for BookProcessor {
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
        Opcode::BOOK_DATA => Box::new(book_data::Handler),
        Opcode::OPEN_BOOK => Box::new(open_book::Handler),
        Opcode::OPEN_BOOK_NEW => Box::new(open_book_new::Handler),
        Opcode::BULLETIN_BOARD => Box::new(bulletin_board::Handler),
        Opcode::BOARD_HEADER => Box::new(board_header::Handler),
        Opcode::BOARD_MESSAGE => Box::new(board_message::Handler),
        Opcode::BOARD_POST => Box::new(board_post::Handler),
        _ => return None,
    })
}

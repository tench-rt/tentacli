mod compressed_gump;
mod display_gump;
mod mahjong;
mod object_help;
mod open_menu;
mod open_url;
mod sign_gump;
mod target;
mod text_entry;
mod tip;

use super::processors::Inspect;
use crate::client::prelude::*;
use crate::plugins::games::uo::opcodes::Opcode;

pub(super) struct DialogProcessor;

impl Processor for DialogProcessor {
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
        Opcode::OPEN_MENU => Box::new(open_menu::Handler),
        Opcode::SIGN_GUMP => Box::new(sign_gump::Handler),
        Opcode::OPEN_URL => Box::new(open_url::Handler),
        Opcode::TIP => Box::new(tip::Handler),
        Opcode::TEXT_ENTRY => Box::new(text_entry::Handler),
        Opcode::DISPLAY_GUMP => Box::new(display_gump::Handler),
        Opcode::COMPRESSED_GUMP => Box::new(compressed_gump::Handler),
        Opcode::OBJECT_HELP => Box::new(object_help::Handler),
        Opcode::TARGET => Box::new(target::Handler),
        Opcode::MAHJONG => Box::new(mahjong::Handler),
        _ => return None,
    })
}

mod emoji;
mod emote;
mod notice;
mod open_sign;
mod sign;
mod text;

use crate::client::prelude::*;
use crate::plugins::games::terraria::opcodes::{Module, Opcode};

pub(super) struct ChatProcessor;

impl Processor for ChatProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::OPEN_SIGN_REQUEST) => vec![Box::new(open_sign::Handler)],
            PacketOpcode::U8(Opcode::OPEN_SIGN_RESPONSE) => vec![Box::new(sign::Handler)],
            PacketOpcode::U8(Opcode::SYNC_EMOTE_BUBBLE) => vec![Box::new(emote::Handler)],
            PacketOpcode::U8(Opcode::SMART_TEXT_MESSAGE) => vec![Box::new(notice::Handler)],
            PacketOpcode::U8(Opcode::EMOJI) => vec![Box::new(emoji::Handler)],
            PacketOpcode::U32(Module::NET_TEXT) => vec![Box::new(text::Handler)],
            _ => vec![],
        })
    }
}

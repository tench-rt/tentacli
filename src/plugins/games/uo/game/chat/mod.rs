mod ascii_message;
mod ascii_prompt;
mod ascii_speech;
mod change_speech_colors;
mod chat_message;
mod localized_affix;
mod localized_message;
mod unicode_message;
mod unicode_prompt;

use super::processors::Inspect;
use crate::client::prelude::*;
use crate::plugins::games::uo::opcodes::Opcode;

pub(super) struct ChatProcessor;

impl Processor for ChatProcessor {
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
        Opcode::ASCII_MESSAGE => Box::new(ascii_message::Handler),
        Opcode::UNICODE_MESSAGE => Box::new(unicode_message::Handler),
        Opcode::LOCALIZED_MESSAGE => Box::new(localized_message::Handler),
        Opcode::ASCII_SPEECH => Box::new(ascii_speech::Handler),
        Opcode::CHAT_MESSAGE => Box::new(chat_message::Handler),
        Opcode::LOCALIZED_AFFIX => Box::new(localized_affix::Handler),
        Opcode::ASCII_PROMPT => Box::new(ascii_prompt::Handler),
        Opcode::UNICODE_PROMPT => Box::new(unicode_prompt::Handler),
        Opcode::CHANGE_SPEECH_COLORS => Box::new(change_speech_colors::Handler),
        _ => return None,
    })
}

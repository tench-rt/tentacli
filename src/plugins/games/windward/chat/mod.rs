mod global;
mod notice;
mod whisper;
mod zone;

use crate::client::prelude::*;
use crate::plugins::games::windward::opcodes::Method;

pub(super) struct ChatProcessor;

impl Processor for ChatProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::Text(name) => match name.as_str() {
                Method::LOCAL => vec![Box::new(zone::Handler)],
                Method::LOCAL_ALT => vec![Box::new(zone::Handler)],
                Method::GLOBAL => vec![Box::new(global::Handler)],
                Method::GLOBAL_ALT => vec![Box::new(global::Handler)],
                Method::WHISPER => vec![Box::new(whisper::Handler)],
                Method::NOTICE => vec![Box::new(notice::Handler)],
                _ => vec![],
            },
            _ => vec![],
        })
    }
}

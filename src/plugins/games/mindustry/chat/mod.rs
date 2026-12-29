mod announce;
mod info_message;
mod ping_location;
mod send_chat_message;
mod send_message;
mod send_message_2;
mod types;

use crate::client::prelude::*;
use crate::plugins::games::mindustry::opcodes::Opcode;

pub(super) struct ChatProcessor;

impl Processor for ChatProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::SEND_MESSAGE_2) => vec![Box::new(send_message_2::Handler)],
            PacketOpcode::U8(Opcode::SEND_MESSAGE) => vec![Box::new(send_message::Handler)],
            PacketOpcode::U8(Opcode::SEND_CHAT_MESSAGE) => {
                vec![Box::new(send_chat_message::Handler)]
            }
            PacketOpcode::U8(Opcode::ANNOUNCE) => vec![Box::new(announce::Handler)],
            PacketOpcode::U8(Opcode::INFO_MESSAGE) => vec![Box::new(info_message::Handler)],
            PacketOpcode::U8(Opcode::PING_LOCATION) => vec![Box::new(ping_location::Handler)],
            _ => vec![],
        })
    }
}

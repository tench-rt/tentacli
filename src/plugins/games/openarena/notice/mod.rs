mod rejection;
mod text;
mod types;

use crate::client::prelude::*;
use crate::plugins::games::openarena::opcodes::ConnectionlessOpcode as Opcode;

pub(super) struct NoticeProcessor;

impl Processor for NoticeProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let PacketOpcode::Text(command) = opcode else {
            return Ok(vec![]);
        };
        Ok(match command.as_str() {
            Opcode::CHALLENGE_RESPONSE
            | Opcode::CONNECT_RESPONSE
            | Opcode::GET_CHALLENGE
            | Opcode::CONNECT => vec![],
            Opcode::PRINT | Opcode::DISCONNECT => vec![Box::new(rejection::Handler)],
            // Status responses and unrecognized extensions are display-only.
            _ => vec![Box::new(text::Handler)],
        })
    }
}

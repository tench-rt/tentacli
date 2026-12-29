mod request_voice;
mod say;
mod server_name;
mod voice_mask;
mod welcome;

use crate::client::prelude::*;
use crate::plugins::games::cs16::opcodes::UserMessage as Opcode;

pub struct ChatProcessor;

impl Processor for ChatProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let PacketOpcode::Text(code) = opcode else {
            return Ok(vec![]);
        };
        Ok(match code.as_str() {
            Opcode::SAY_TEXT => vec![Box::new(say::Handler)],
            Opcode::REQ_STATE => vec![Box::new(request_voice::Handler)],
            Opcode::VOICE_MASK => vec![Box::new(voice_mask::Handler)],
            Opcode::MOTD => vec![Box::new(welcome::Handler)],
            Opcode::SERVER_NAME => vec![Box::new(server_name::Handler)],
            _ => vec![],
        })
    }
}

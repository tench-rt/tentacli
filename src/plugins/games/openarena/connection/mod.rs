mod challenge_response;
mod connect_response;
mod get_challenge;
mod types;

pub(super) use get_challenge::Builder;
pub(super) use types::field;

use crate::client::prelude::*;
use crate::plugins::games::openarena::opcodes::ConnectionlessOpcode as Opcode;

pub(super) struct HandshakeProcessor;

impl Processor for HandshakeProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let PacketOpcode::Text(command) = opcode else {
            return Ok(vec![]);
        };
        Ok(match command.as_str() {
            Opcode::CHALLENGE_RESPONSE => vec![Box::new(challenge_response::Handler)],
            Opcode::CONNECT_RESPONSE => vec![Box::new(connect_response::Handler)],
            _ => vec![],
        })
    }
}

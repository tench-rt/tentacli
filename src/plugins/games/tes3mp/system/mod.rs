mod disconnect;
mod handshake;
mod heartbeat;
mod preinit;

use super::opcodes::Opcode;
use crate::client::prelude::*;
pub(super) use preinit::manifest;

pub(super) struct SystemProcessor;

impl Processor for SystemProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match u8::try_from(opcode)? {
            Opcode::ID_GAME_PREINIT => vec![Box::new(preinit::Handler)],
            Opcode::ID_SYSTEM_HANDSHAKE => vec![Box::new(handshake::Handler)],
            Opcode::ID_CONNECTED_PING | Opcode::ID_CONNECTED_PONG => {
                vec![Box::new(heartbeat::Handler)]
            }
            Opcode::ID_DISCONNECTION_NOTIFICATION => vec![Box::new(disconnect::Handler)],
            _ => vec![],
        })
    }
}

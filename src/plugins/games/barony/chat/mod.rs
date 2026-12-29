mod callout;
mod dialogue;
mod game_message;
mod lobby_message;

use crate::client::prelude::*;
use crate::plugins::games::barony::frame;
use crate::plugins::games::barony::opcodes::Opcode;

pub(super) struct ChatProcessor;

impl Processor for ChatProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let Some(tag) = frame::tag(opcode) else {
            return Ok(vec![]);
        };
        Ok(match tag {
            Opcode::BUBL => vec![Box::new(dialogue::Handler)],
            Opcode::CALL => vec![Box::new(callout::Handler)],
            Opcode::CMSG => vec![Box::new(lobby_message::Handler)],
            Opcode::MSGS => vec![Box::new(game_message::Handler)],
            _ => vec![],
        })
    }

    fn inspect_outgoing(&self, packet: &mut Packet, _: &CtxMap) -> anyhow::Result<()> {
        let Some(tag) = frame::tag(&packet.metadata.opcode) else {
            return Ok(());
        };
        match tag {
            Opcode::CMSG => lobby_message::inspect(packet),
            Opcode::MSGS => game_message::inspect(packet),
            _ => Ok(()),
        }
    }
}

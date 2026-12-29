mod close;
mod contents;
mod loot;
mod open;
mod remove;

use crate::client::prelude::*;
use crate::plugins::games::barony::frame;
use crate::plugins::games::barony::opcodes::Opcode;

pub(super) struct ChestProcessor;

impl Processor for ChestProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let Some(tag) = frame::tag(opcode) else {
            return Ok(vec![]);
        };
        Ok(match tag {
            Opcode::CHST => vec![Box::new(open::Handler)],
            Opcode::CITM => vec![Box::new(contents::Handler)],
            Opcode::CCLS => vec![Box::new(close::Handler)],
            _ => vec![],
        })
    }

    fn inspect_outgoing(&self, packet: &mut Packet, _: &CtxMap) -> anyhow::Result<()> {
        let Some(tag) = frame::tag(&packet.metadata.opcode) else {
            return Ok(());
        };
        match tag {
            Opcode::CCLS => close::inspect(packet),
            Opcode::LOOT => loot::inspect(packet),
            Opcode::RCIT => remove::inspect(packet),
            _ => Ok(()),
        }
    }
}

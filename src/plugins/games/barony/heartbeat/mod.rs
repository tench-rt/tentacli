mod keep_alive;
mod probe;
mod reply;
mod types;

pub(super) use keep_alive::request as keep_alive;

use crate::client::prelude::*;
use crate::plugins::games::barony::frame;
use crate::plugins::games::barony::opcodes::Opcode;

pub(super) struct HeartbeatProcessor;

impl Processor for HeartbeatProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let Some(tag) = frame::tag(opcode) else {
            return Ok(vec![]);
        };
        Ok(match tag {
            Opcode::KPAL => vec![Box::new(keep_alive::Handler)],
            Opcode::PNGU => vec![Box::new(probe::Handler)],
            Opcode::PNGR => vec![Box::new(reply::Handler)],
            _ => vec![],
        })
    }

    fn inspect_outgoing(&self, packet: &mut Packet, _: &CtxMap) -> anyhow::Result<()> {
        let Some(tag) = frame::tag(&packet.metadata.opcode) else {
            return Ok(());
        };
        match tag {
            Opcode::KPAL => keep_alive::inspect(packet),
            Opcode::PNGU => probe::inspect(packet),
            Opcode::PNGR => reply::inspect(packet),
            _ => Ok(()),
        }
    }
}

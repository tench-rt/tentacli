mod change;
mod create_wall;
mod destroy_wall;
mod destroy_wall_and_ceiling;
mod ping;
mod tile;
mod types;

use crate::client::prelude::*;
use crate::plugins::games::barony::frame;
use crate::plugins::games::barony::opcodes::Opcode;

pub(super) struct LevelProcessor;

impl Processor for LevelProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let Some(tag) = frame::tag(opcode) else {
            return Ok(vec![]);
        };
        Ok(match tag {
            Opcode::LVLC | Opcode::LVLR => vec![Box::new(change::Handler)],
            Opcode::WALC => vec![Box::new(create_wall::Handler)],
            Opcode::WALD => vec![Box::new(destroy_wall::Handler)],
            Opcode::WACD => vec![Box::new(destroy_wall_and_ceiling::Handler)],
            Opcode::MAPT => vec![Box::new(tile::Handler)],
            Opcode::PMAP => vec![Box::new(ping::Handler)],
            _ => vec![],
        })
    }

    fn inspect_outgoing(&self, packet: &mut Packet, _: &CtxMap) -> anyhow::Result<()> {
        let Some(tag) = frame::tag(&packet.metadata.opcode) else {
            return Ok(());
        };
        match tag {
            Opcode::PMAP => ping::inspect(packet),
            _ => Ok(()),
        }
    }
}

mod ghost;
mod ghost_move;
mod player_move;
mod resurrect;
mod shield;
mod sneak;
mod teleport;
mod types;

use crate::client::prelude::*;
use crate::plugins::games::barony::frame;
use crate::plugins::games::barony::opcodes::Opcode;

pub(super) struct MovementProcessor;

impl Processor for MovementProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let Some(tag) = frame::tag(opcode) else {
            return Ok(vec![]);
        };
        Ok(match tag {
            Opcode::PMOV => vec![Box::new(player_move::Handler)],
            Opcode::GMOV => vec![Box::new(ghost_move::Handler)],
            Opcode::TELE => vec![Box::new(teleport::Handler)],
            Opcode::SHLD => vec![Box::new(shield::Handler)],
            Opcode::SNEK => vec![Box::new(sneak::Handler)],
            _ => vec![],
        })
    }

    fn inspect_outgoing(&self, packet: &mut Packet, _: &CtxMap) -> anyhow::Result<()> {
        let Some(tag) = frame::tag(&packet.metadata.opcode) else {
            return Ok(());
        };
        match tag {
            Opcode::PMOV => player_move::inspect(packet),
            Opcode::GMOV => ghost_move::inspect(packet),
            Opcode::SHLD => shield::inspect(packet),
            Opcode::SNEK => sneak::inspect(packet),
            Opcode::GHOS => ghost::inspect(packet),
            Opcode::REZZ => resurrect::inspect(packet),
            _ => Ok(()),
        }
    }
}

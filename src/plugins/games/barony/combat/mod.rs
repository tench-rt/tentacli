mod attack;
mod cast_spell;
mod damage_indicator;
mod damage_number;
mod death;
mod kill;
mod target_health;

use crate::client::prelude::*;
use crate::plugins::games::barony::frame;
use crate::plugins::games::barony::opcodes::Opcode;

pub(super) struct CombatProcessor;

impl Processor for CombatProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let Some(tag) = frame::tag(opcode) else {
            return Ok(vec![]);
        };
        Ok(match tag {
            Opcode::DMGG => vec![Box::new(damage_number::Handler)],
            Opcode::ENHP => vec![Box::new(target_health::Handler)],
            Opcode::DAMI => vec![Box::new(damage_indicator::Handler)],
            Opcode::MKIL => vec![Box::new(kill::Handler)],
            Opcode::UDIE => vec![Box::new(death::Handler)],
            _ => vec![],
        })
    }

    fn inspect_outgoing(&self, packet: &mut Packet, _: &CtxMap) -> anyhow::Result<()> {
        let Some(tag) = frame::tag(&packet.metadata.opcode) else {
            return Ok(());
        };
        match tag {
            Opcode::ATAK => attack::inspect(packet),
            Opcode::SPEL => cast_spell::inspect(packet),
            _ => Ok(()),
        }
    }
}

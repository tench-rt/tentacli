mod baseline;
mod delta_snapshot;
mod snapshot;
mod types;

use crate::client::prelude::*;
use crate::plugins::games::cs16::goldsrc::opcodes::Service as Opcode;

pub struct EntityProcessor;

impl Processor for EntityProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let PacketOpcode::U8(code) = opcode else {
            return Ok(vec![]);
        };
        Ok(match *code {
            Opcode::SVC_SPAWNBASELINE => vec![Box::new(baseline::Handler)],
            Opcode::SVC_PACKETENTITIES => vec![Box::new(snapshot::Handler)],
            Opcode::SVC_DELTAPACKETENTITIES => vec![Box::new(delta_snapshot::Handler)],
            _ => vec![],
        })
    }
}

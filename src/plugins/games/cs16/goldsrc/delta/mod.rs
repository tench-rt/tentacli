mod description;
mod types;

pub use types::{Field, read_delta};

use crate::client::prelude::*;
use crate::plugins::games::cs16::goldsrc::opcodes::Service as Opcode;

pub struct DeltaProcessor;

impl Processor for DeltaProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let PacketOpcode::U8(code) = opcode else {
            return Ok(vec![]);
        };
        Ok(match *code {
            Opcode::SVC_DELTADESCRIPTION => vec![Box::new(description::Handler)],
            _ => vec![],
        })
    }
}

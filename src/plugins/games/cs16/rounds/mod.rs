mod announcement;
mod clock;
mod radio;
mod show_clock;
mod spectator_update;
mod types;

pub(super) use types::{bomb, radio_phrase};

use crate::client::prelude::*;
use crate::plugins::games::cs16::opcodes::UserMessage as Opcode;

pub struct RoundProcessor;

impl Processor for RoundProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let PacketOpcode::Text(code) = opcode else {
            return Ok(vec![]);
        };
        Ok(match code.as_str() {
            Opcode::HLTV => vec![Box::new(spectator_update::Handler)],
            Opcode::ROUND_TIME => vec![Box::new(clock::Handler)],
            Opcode::SHOW_TIMER => vec![Box::new(show_clock::Handler)],
            Opcode::TEXT_MSG => vec![Box::new(announcement::Handler)],
            Opcode::SEND_AUDIO => vec![Box::new(radio::Handler)],
            _ => vec![],
        })
    }
}

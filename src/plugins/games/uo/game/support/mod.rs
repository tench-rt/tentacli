mod gm_single;
mod help_queue_count;
mod help_queue_request;
mod request_assistance;

use super::processors::Inspect;
use crate::client::prelude::*;
use crate::plugins::games::uo::opcodes::Opcode;

pub(super) struct SupportProcessor;

impl Processor for SupportProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match handler(u8::try_from(opcode)?) {
            Some(handler) => vec![handler],
            None => vec![],
        })
    }
}

pub(super) fn handler(opcode: u8) -> Option<Box<dyn Inspect>> {
    Some(match opcode {
        Opcode::HELP_QUEUE_REQUEST => Box::new(help_queue_request::Handler),
        Opcode::HELP_QUEUE_COUNT => Box::new(help_queue_count::Handler),
        Opcode::REQUEST_ASSISTANCE => Box::new(request_assistance::Handler),
        Opcode::GM_SINGLE => Box::new(gm_single::Handler),
        _ => return None,
    })
}

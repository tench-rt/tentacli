mod ping;
mod time_sync_request;
mod time_sync_response;
mod trip_time;

pub(super) use ping::start;

use super::processors::Inspect;
use crate::client::prelude::*;
use crate::plugins::games::uo::opcodes::Opcode;

pub(super) struct TimingProcessor;

impl Processor for TimingProcessor {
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
        Opcode::PING => Box::new(ping::Handler),
        Opcode::TRIP_TIME | Opcode::USER_TRIP_TIME => Box::new(trip_time::Handler),
        Opcode::TIME_SYNC_REQUEST => Box::new(time_sync_request::Handler),
        Opcode::TIME_SYNC_RESPONSE => Box::new(time_sync_response::Handler),
        _ => return None,
    })
}

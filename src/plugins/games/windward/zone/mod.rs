mod directory;
mod host;
mod info;
mod joined;
mod joining;
mod leave;
mod level;
mod lock;
mod types;

pub(super) use directory::request_list;
pub(super) use types::{MAP, channel_info};

use crate::client::prelude::*;
use crate::plugins::games::windward::opcodes::Opcode;

pub(super) struct ZoneProcessor;

impl Processor for ZoneProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::RESPONSE_CHANNEL_LIST) => vec![Box::new(directory::Handler)],
            PacketOpcode::U8(Opcode::RESPONSE_JOINING_CHANNEL) => vec![Box::new(joining::Handler)],
            PacketOpcode::U8(Opcode::RESPONSE_JOIN_CHANNEL) => vec![Box::new(joined::Handler)],
            PacketOpcode::U8(Opcode::RESPONSE_LEAVE_CHANNEL) => vec![Box::new(leave::Handler)],
            PacketOpcode::U8(Opcode::RESPONSE_LOAD_LEVEL) => vec![Box::new(level::Handler)],
            PacketOpcode::U8(Opcode::RESPONSE_SET_HOST) => vec![Box::new(host::Handler)],
            PacketOpcode::U8(Opcode::RESPONSE_SET_CHANNEL_DATA) => vec![Box::new(info::Handler)],
            PacketOpcode::U8(Opcode::RESPONSE_LOCK_CHANNEL) => vec![Box::new(lock::Handler)],
            _ => vec![],
        })
    }
}

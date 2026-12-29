mod connect;
mod framework_ping;
mod kick;
mod kick_reason;
mod ping;
mod ping_response;
mod register_tcp;
mod register_udp;
mod types;

pub(super) use register_tcp::register;
pub(super) use register_udp::Identity;

use crate::client::prelude::*;
use crate::plugins::games::mindustry::opcodes::{Framework, Opcode};

pub(super) struct ConnectionProcessor;

impl Processor for ConnectionProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U16(Framework::REGISTER_TCP) => vec![Box::new(register_tcp::Handler)],
            PacketOpcode::U16(Framework::REGISTER_UDP) => vec![Box::new(register_udp::Handler)],
            PacketOpcode::U16(Framework::PING) => vec![Box::new(framework_ping::Handler)],
            PacketOpcode::U8(Opcode::PING) => vec![Box::new(ping::Handler)],
            PacketOpcode::U8(Opcode::PING_RESPONSE) => vec![Box::new(ping_response::Handler)],
            PacketOpcode::U8(Opcode::CONNECT) => vec![Box::new(connect::Handler)],
            PacketOpcode::U8(Opcode::KICK) => vec![Box::new(kick::Handler)],
            PacketOpcode::U8(Opcode::KICK_2) => vec![Box::new(kick_reason::Handler)],
            _ => vec![],
        })
    }
}

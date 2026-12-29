mod accepted;
mod challenge;
mod notice;
mod reject;
mod steam;
mod types;

use super::opcodes::Connectionless as Opcode;
use crate::client::prelude::*;

pub use challenge::Builder;
pub(in crate::plugins::games::cs16) use steam::{SteamRuntime, SteamSession};

pub struct ConnectionProcessor;

impl Processor for ConnectionProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let PacketOpcode::Text(tag) = opcode else {
            return Ok(vec![]);
        };
        Ok(match tag.as_str() {
            Opcode::S2C_CHALLENGE => vec![Box::new(challenge::Handler)],
            Opcode::S2C_CONNECTION => vec![Box::new(accepted::Handler)],
            Opcode::S2C_REJECT | Opcode::S2C_REJECT_BADPASSWORD => vec![Box::new(reject::Handler)],
            _ => vec![Box::new(notice::Handler)],
        })
    }
}

mod afk;
mod ready;
mod regional;
mod respawn;
mod spawn;
mod start;
mod summary;
#[cfg(test)]
mod tests;
mod types;

pub(super) use spawn::{Spawn, advance, created};

use crate::client::prelude::*;
use crate::plugins::games::windward::opcodes::Method;

pub(super) struct AvatarProcessor;

impl Processor for AvatarProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::Text(name) => match name.as_str() {
                Method::AFK => vec![Box::new(afk::Handler)],
                Method::READY_TO_RESPAWN => vec![Box::new(ready::Handler)],
                Method::RESPAWN => vec![Box::new(respawn::Handler)],
                Method::REGIONAL_DATA => vec![Box::new(regional::Handler)],
                Method::SUMMARY => vec![Box::new(summary::Handler)],
                Method::START_FACTION => vec![Box::new(start::Handler)],
                _ => vec![],
            },
            _ => vec![],
        })
    }
}

mod afk;
mod regional;
mod start;
mod summary;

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
                Method::REGIONAL_DATA => vec![Box::new(regional::Handler)],
                Method::SUMMARY => vec![Box::new(summary::Handler)],
                Method::START_FACTION => vec![Box::new(start::Handler)],
                _ => vec![],
            },
            _ => vec![],
        })
    }
}

mod disconnect;
mod error;
mod identify;
mod options;
mod types;

pub(super) use identify::Identify;
pub(super) use types::{Live, Phase, reject};

use crate::client::prelude::*;
use crate::plugins::games::windward::opcodes::Opcode;

pub(super) struct ConnectionProcessor;

impl Processor for ConnectionProcessor {
    fn init(&mut self, ctx: &mut CtxMap) -> anyhow::Result<()> {
        ctx.entry::<super::objects::World>().or_default().reset();
        Ok(())
    }

    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::RESPONSE_ID) => vec![Box::new(identify::Handler)],
            PacketOpcode::U8(Opcode::ERROR) => vec![Box::new(error::Handler)],
            PacketOpcode::U8(Opcode::DISCONNECT) => vec![Box::new(disconnect::Handler)],
            PacketOpcode::U8(
                Opcode::RESPONSE_RELOAD_SERVER_CONFIG
                | Opcode::REQUEST_SET_SERVER_OPTION
                | Opcode::RESPONSE_SET_SERVER_OPTION,
            ) => vec![Box::new(options::Handler)],
            _ => vec![],
        })
    }
}

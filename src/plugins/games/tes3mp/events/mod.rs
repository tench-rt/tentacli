mod observe;
mod types;

use super::opcodes::Opcode as Op;
use crate::client::prelude::*;
pub(super) use types::{Tracker, cell_label, position};

pub(super) struct EventProcessor;

impl Processor for EventProcessor {
    fn init(&mut self, ctx: &mut CtxMap) -> anyhow::Result<()> {
        // A new connection or TEN stream starts a fresh reference namespace.
        ctx.insert(Tracker::default());
        Ok(())
    }

    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match u8::try_from(opcode)? {
            Op::ID_USER_MYID..=Op::ID_PLAYER_COOLDOWNS => vec![Box::new(observe::Handler)],
            _ => vec![],
        })
    }
}

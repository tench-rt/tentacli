mod entities;
mod inventory;
mod map;
mod observe;
mod types;

use super::opcodes::Opcode;
use crate::client::prelude::*;
pub(super) use map::RADIUS;
pub(super) use types::Tracker;

pub(super) struct ObservationProcessor;

impl Processor for ObservationProcessor {
    fn init(&mut self, ctx: &mut CtxMap) -> anyhow::Result<()> {
        ctx.remove::<super::level::types::Bounds>();
        Tracker::restart(ctx);
        Ok(())
    }

    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match u16::try_from(opcode)? {
            Opcode::SERVER_STATUS..=Opcode::STEAM_INVITE => vec![Box::new(observe::Handler)],
            _ => vec![],
        })
    }
}

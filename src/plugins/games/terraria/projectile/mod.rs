mod kill;
mod portal;
mod sync;
mod trackers;

use crate::client::prelude::*;
use crate::plugins::games::terraria::opcodes::Opcode;

pub(super) struct ProjectileProcessor;

impl Processor for ProjectileProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::SYNC_PROJECTILE) => vec![Box::new(sync::Handler)],
            PacketOpcode::U8(Opcode::KILL_PROJECTILE) => vec![Box::new(kill::Handler)],
            PacketOpcode::U8(Opcode::MURDER_SOMEONE_ELSES_PORTAL) => {
                vec![Box::new(portal::Handler)]
            }
            PacketOpcode::U8(Opcode::SYNC_PROJECTILE_TRACKERS) => vec![Box::new(trackers::Handler)],
            _ => vec![],
        })
    }
}

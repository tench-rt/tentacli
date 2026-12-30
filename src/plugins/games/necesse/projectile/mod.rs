mod hit;
mod position_update;
mod remove_projectile;
mod spawn_projectile;
mod target_update;
pub(super) mod types;

use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct ProjectileProcessor;

impl Processor for ProjectileProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match u16::try_from(opcode)? {
            Opcode::SPAWN_PROJECTILE => vec![Box::new(spawn_projectile::Handler)],
            Opcode::REMOVE_PROJECTILE => vec![Box::new(remove_projectile::Handler)],
            Opcode::PROJECTILE_HIT => vec![Box::new(hit::Handler)],
            Opcode::PROJECTILE_POSITION_UPDATE => vec![Box::new(position_update::Handler)],
            Opcode::PROJECTILE_TARGET_UPDATE => vec![Box::new(target_update::Handler)],
            _ => vec![],
        })
    }
}

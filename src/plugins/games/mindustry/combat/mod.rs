mod create_bullet;
mod logic_explosion;
mod spawn_effect;
mod types;
mod unit_cap_death;
mod unit_death;
mod unit_despawn;
mod unit_destroy;
mod unit_env_death;
mod unit_safe_death;

use crate::client::prelude::*;
use crate::plugins::games::mindustry::opcodes::Opcode;

pub(super) struct CombatProcessor;

impl Processor for CombatProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::UNIT_DEATH) => vec![Box::new(unit_death::Handler)],
            PacketOpcode::U8(Opcode::UNIT_DESTROY) => vec![Box::new(unit_destroy::Handler)],
            PacketOpcode::U8(Opcode::UNIT_CAP_DEATH) => vec![Box::new(unit_cap_death::Handler)],
            PacketOpcode::U8(Opcode::UNIT_DESPAWN) => vec![Box::new(unit_despawn::Handler)],
            PacketOpcode::U8(Opcode::UNIT_ENV_DEATH) => vec![Box::new(unit_env_death::Handler)],
            PacketOpcode::U8(Opcode::UNIT_SAFE_DEATH) => vec![Box::new(unit_safe_death::Handler)],
            PacketOpcode::U8(Opcode::CREATE_BULLET) => vec![Box::new(create_bullet::Handler)],
            PacketOpcode::U8(Opcode::LOGIC_EXPLOSION) => vec![Box::new(logic_explosion::Handler)],
            PacketOpcode::U8(Opcode::SPAWN_EFFECT) => vec![Box::new(spawn_effect::Handler)],
            _ => vec![],
        })
    }
}

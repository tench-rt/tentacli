mod adjust;
mod aim;
mod buff;
mod buffs;
mod fire;
mod health;
mod kill;
mod kills;
mod repair;
mod shot;

use crate::client::prelude::*;
use crate::plugins::games::windward::opcodes::{Call, Method};

pub(super) struct CombatProcessor;

impl Processor for CombatProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Call::HEALTH) => vec![Box::new(health::Handler)],
            PacketOpcode::U8(Call::ADJUST_HP) => vec![Box::new(adjust::Handler)],
            PacketOpcode::U8(Call::FIRE) => vec![Box::new(fire::Handler)],
            PacketOpcode::U8(Call::FIRE_PREFAB) => vec![Box::new(shot::Handler)],
            PacketOpcode::U8(Call::AIM) => vec![Box::new(aim::Handler)],
            PacketOpcode::U8(Call::BUFF) => vec![Box::new(buff::Handler)],
            PacketOpcode::U8(Call::BUFFS) => vec![Box::new(buffs::Handler)],
            PacketOpcode::Text(name) => match name.as_str() {
                Method::KILLS => vec![Box::new(kills::Handler)],
                Method::KILL => vec![Box::new(kill::Handler)],
                Method::REPAIR => vec![Box::new(repair::Handler)],
                _ => vec![],
            },
            _ => vec![],
        })
    }
}

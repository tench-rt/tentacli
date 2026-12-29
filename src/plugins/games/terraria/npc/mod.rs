mod catch;
mod coins;
mod fishing;
mod home;
mod immunity;
mod leashed;
mod release;
mod sync;
mod town_name;

use crate::client::prelude::*;
use crate::plugins::games::terraria::opcodes::{Module, Opcode};

pub(super) struct NpcProcessor;

impl Processor for NpcProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::SYNC_NPC) => vec![Box::new(sync::Handler)],
            PacketOpcode::U8(Opcode::TOWN_NPC_INFO) => vec![Box::new(town_name::Handler)],
            PacketOpcode::U8(Opcode::NPC_HOME) => vec![Box::new(home::Handler)],
            PacketOpcode::U8(Opcode::BUG_CATCHING) => vec![Box::new(catch::Handler)],
            PacketOpcode::U8(Opcode::BUG_RELEASING) => vec![Box::new(release::Handler)],
            PacketOpcode::U8(Opcode::SYNC_EXTRA_VALUE) => vec![Box::new(coins::Handler)],
            PacketOpcode::U8(Opcode::FISH_OUT_NPC) => vec![Box::new(fishing::Handler)],
            PacketOpcode::U8(Opcode::TAMPER_WITH_NPC) => vec![Box::new(immunity::Handler)],
            PacketOpcode::U32(Module::NET_LEASHED_ENTITY) => vec![Box::new(leashed::Handler)],
            _ => vec![],
        })
    }
}

mod apply_npc;
mod nebula;
mod npc;
mod player;
mod pvp;
mod remove_npc;

use crate::client::prelude::*;
use crate::plugins::games::terraria::opcodes::Opcode;

pub(super) struct BuffProcessor;

impl Processor for BuffProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::PLAYER_BUFFS) => vec![Box::new(player::Handler)],
            PacketOpcode::U8(Opcode::ADD_NPC_BUFF) => vec![Box::new(apply_npc::Handler)],
            PacketOpcode::U8(Opcode::NPC_BUFFS) => vec![Box::new(npc::Handler)],
            PacketOpcode::U8(Opcode::ADD_PLAYER_BUFF_PVP) => vec![Box::new(pvp::Handler)],
            PacketOpcode::U8(Opcode::NEBULA_LEVELUP_REQUEST) => vec![Box::new(nebula::Handler)],
            PacketOpcode::U8(Opcode::REQUEST_NPC_BUFF_REMOVAL) => {
                vec![Box::new(remove_npc::Handler)]
            }
            _ => vec![],
        })
    }
}

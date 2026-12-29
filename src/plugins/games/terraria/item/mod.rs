mod despawn;
mod owner;
mod position;
mod release;
mod shimmer;
mod sync;
mod tweak;

use crate::client::prelude::*;
use crate::plugins::games::terraria::opcodes::Opcode;

pub(super) struct ItemProcessor;

impl Processor for ItemProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::ITEM_OWNER) => vec![Box::new(owner::Handler)],
            PacketOpcode::U8(Opcode::RELEASE_ITEM_OWNERSHIP) => vec![Box::new(release::Handler)],
            PacketOpcode::U8(Opcode::ITEM_TWEAKER) => vec![Box::new(tweak::Handler)],
            PacketOpcode::U8(Opcode::SHIMMER_ACTIONS) => vec![Box::new(shimmer::Handler)],
            PacketOpcode::U8(Opcode::SYNC_ITEM_DESPAWN) => vec![Box::new(despawn::Handler)],
            PacketOpcode::U8(Opcode::ITEM_POSITION) => vec![Box::new(position::Handler)],
            PacketOpcode::U8(Opcode::SYNC_ITEM | Opcode::SPAWN_INSTANCED_ITEM) => {
                vec![Box::new(sync::Handler)]
            }
            _ => vec![],
        })
    }
}

mod connected;
mod disconnected;
mod joined;
mod left;
mod rename;
mod sync;
mod types;

pub(super) use sync::profile;
pub(super) use types::{Profile, Version};

use crate::client::prelude::*;
use crate::plugins::games::windward::opcodes::Opcode;

pub(super) struct PlayerProcessor;

impl Processor for PlayerProcessor {
    fn replay_outgoing(&self, packet: &mut Packet, ctx: &mut CtxMap) -> anyhow::Result<()> {
        if matches!(
            packet.metadata.opcode,
            PacketOpcode::U8(Opcode::SYNC_PLAYER_DATA)
        ) {
            sync::restore(packet, ctx)?;
        }
        Ok(())
    }

    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::PLAYER_CONNECTED) => vec![Box::new(connected::Handler)],
            PacketOpcode::U8(Opcode::RESPONSE_PLAYER_JOINED) => vec![Box::new(joined::Handler)],
            PacketOpcode::U8(Opcode::RESPONSE_RENAME_PLAYER) => vec![Box::new(rename::Handler)],
            PacketOpcode::U8(Opcode::SYNC_PLAYER_DATA) => vec![Box::new(sync::Handler)],
            PacketOpcode::U8(Opcode::RESPONSE_PLAYER_LEFT) => vec![Box::new(left::Handler)],
            PacketOpcode::U8(Opcode::PLAYER_DISCONNECTED) => vec![Box::new(disconnected::Handler)],
            _ => vec![],
        })
    }
}

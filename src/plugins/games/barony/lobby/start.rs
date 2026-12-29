use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use super::super::{frame, opcodes::Opcode};
use super::Session;
use crate::client::SharedContext;
use crate::client::prelude::*;

// STRT and RSTR share their layout. Restarting changes the game key
// while keeping the lobby and its reliable sequence numbers.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // SV_FLAG_* in net.hpp. Bits 0..4 toggle cheats, friendly fire, minotaurs, hunger and
    // traps. Bits 5..9 toggle hardcore, classic mode, keep inventory, life saving and assist
    // items.
    server_flags: u32,
    // Identity of this run, refreshed on restart.
    game_key: u32,
    // Zero starts a fresh game. The host can instead ask the client to load a save.
    load_savegame: u8,
    // Identity of the lobby shared by successive runs.
    lobby_key: u32,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        if frame::unpack(packet, Incoming::unpack)?.is_none()
            || context
                .read()
                .await
                .get::<Session>()
                .and_then(Session::player)
                .is_none()
        {
            return Ok(vec![]);
        }
        let state = if frame::tag(&packet.metadata.opcode) == Some(Opcode::STRT) {
            "started"
        } else {
            "restarted"
        };
        Ok(vec![HandlerOutput::Messages(vec![Message {
            msg_type: MsgType::Info,
            text: format!("Barony game {state}"),
        }])])
    }
}

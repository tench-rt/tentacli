use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;
use std::sync::Arc;
use tokio::sync::RwLock;

use super::super::{frame, opcodes::Opcode};
use super::Session;
use crate::client::prelude::*;

// STRT and RSTR share their layout. Restarting changes the game key
// while keeping the lobby and its reliable sequence numbers.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    server_flags: u32,
    game_key: u32,
    load_savegame: u8,
    lobby_key: u32,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: Arc<RwLock<CtxMap>>,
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

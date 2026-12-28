use async_trait::async_trait;
use serde_json::json;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::client::prelude::*;

use super::Session;
use super::connection::field;
use super::opcodes::ConnectionlessOpcode as Opcode;

pub(super) struct NoticeProcessor;

impl Processor for NoticeProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let PacketOpcode::Text(command) = opcode else {
            return Ok(vec![]);
        };
        Ok(match command.as_str() {
            Opcode::CHALLENGE_RESPONSE
            | Opcode::CONNECT_RESPONSE
            | Opcode::GET_CHALLENGE
            | Opcode::CONNECT => vec![],
            Opcode::PRINT | Opcode::DISCONNECT => vec![Box::new(Notice::Rejection)],
            // Status responses and unrecognized extensions are display-only.
            _ => vec![Box::new(Notice::Text)],
        })
    }
}

enum Notice {
    Rejection,
    Text,
}

#[async_trait]
impl PacketHandler for Notice {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: Arc<RwLock<CtxMap>>,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let text: String = String::from_utf8_lossy(&packet.content.body)
            .trim_end_matches('\0')
            .chars()
            .filter(|ch| !ch.is_control() || *ch == '\n')
            .collect();
        field(packet, "text", 0, packet.content.body.len());
        packet.set_json(serialize_packet_json(&json!({"text": text}))?);
        if matches!(self, Self::Rejection) {
            let ctx = context.read().await;
            let session = Session::get(&ctx)?;
            // Once connected, only an in-channel disconnect command ends the session.
            if !session.connected() {
                return Ok(session
                    .clone()
                    .reject(format!("OpenArena: {}", text.trim())));
            }
        }
        Ok(vec![])
    }
}

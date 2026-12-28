//! Ultima Online Classic client. Login and game use separate TCP connections.

pub mod config;
mod fields;
pub mod game;
mod huffman;
mod inspection;
pub mod login;
mod network;
pub mod opcodes;
pub mod protocol;

use async_trait::async_trait;
use binrw::BinRead;
use regex::Regex;
use serde::Serialize;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::client::prelude::*;
use crate::plugins::games::uo::opcodes::Opcode;

fn message(msg_type: MsgType, text: String) -> HandlerOutput {
    HandlerOutput::Messages(vec![Message { msg_type, text }])
}

fn select<T, F>(
    label: ServerLabel,
    kind: &'static str,
    pattern: &str,
    choices: Vec<(String, T)>,
    build: F,
) -> anyhow::Result<Vec<HandlerOutput>>
where
    T: Send + Sync + 'static,
    F: FnOnce(T) -> anyhow::Result<Vec<HandlerOutput>> + Send + Sync + 'static,
{
    let stop = |reason| {
        vec![
            message(MsgType::Error, reason),
            HandlerOutput::Requests(vec![Request::Drop(label)]),
        ]
    };
    if choices.is_empty() {
        return Ok(stop(format!("No {kind} available")));
    }
    let items = choices
        .iter()
        .map(|(name, _)| name.clone())
        .collect::<Vec<_>>();
    let choose = move |indices: Vec<usize>| {
        let index = indices
            .first()
            .ok_or_else(|| anyhow::anyhow!("Missing {kind} selection"))?;
        let (name, value) = choices
            .into_iter()
            .nth(*index)
            .ok_or_else(|| anyhow::anyhow!("Invalid {kind} selection"))?;
        let mut outputs = vec![message(
            MsgType::Info,
            format!("Selected {kind} \"{name}\""),
        )];
        outputs.extend(build(value)?);
        Ok(outputs)
    };

    if pattern.is_empty() {
        return Ok(vec![HandlerOutput::Requests(vec![Request::InitChoice(
            ChoiceItems(Arc::new(items)),
            Some(Box::new(choose)),
        )])]);
    }

    let regex = Regex::new(pattern)?;
    match items.iter().position(|name| regex.is_match(name)) {
        Some(index) => choose(vec![index]),
        None => Ok(stop(format!("No {kind} matches the configured selection"))),
    }
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct LoginResponse {
    reason: u8,
}

struct LoginMessage;

#[async_trait]
impl PacketHandler for LoginMessage {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: Arc<RwLock<CtxMap>>,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let reason = LoginResponse::unpack(packet)?.reason;
        let message_text = match (u8::try_from(&packet.metadata.opcode)?, reason) {
            (Opcode::LOGIN_REJECT, 0x00) => "Invalid account",
            (Opcode::LOGIN_REJECT, 0x01) => "Account in use",
            (Opcode::LOGIN_REJECT, 0x02) => "Account blocked",
            (Opcode::LOGIN_REJECT, 0x03) => "Invalid password",
            (Opcode::LOGIN_REJECT, 0xFE) => "Account idle",
            (Opcode::LOGIN_REJECT, 0xFF) => "Communication error",
            (Opcode::POPUP_MESSAGE, 1) => "Character does not exist",
            (Opcode::POPUP_MESSAGE, 2) => "Character already exists",
            (Opcode::POPUP_MESSAGE, 5) => "Character already in the world",
            (Opcode::POPUP_MESSAGE, 6) => "Login synchronization error",
            (Opcode::POPUP_MESSAGE, 7) => {
                return Ok(vec![message(MsgType::Info, "Idle warning".into())]);
            }
            _ => "Login rejected",
        };
        Ok(vec![
            message(MsgType::Error, format!("{message_text} (0x{reason:02X})")),
            HandlerOutput::Requests(vec![Request::Disconnect(reason.into())]),
        ])
    }
}

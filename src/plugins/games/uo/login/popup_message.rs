use async_trait::async_trait;

use super::types::LoginResponse;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::message;

// These reason codes describe character or session state. Value 7 is an idle warning, so the
// existing session can continue.
pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let reason = LoginResponse::unpack(packet)?.reason;
        let message_text = match reason {
            1 => "Character does not exist",
            2 => "Character already exists",
            5 => "Character already in the world",
            6 => "Login synchronization error",
            7 => {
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

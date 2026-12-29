use async_trait::async_trait;

use super::types::LoginResponse;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::message;

// The login server reports an account-level reason. The diagnostic text below is local and
// consumes no bytes after the code.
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
            0x00 => "Invalid account",
            0x01 => "Account in use",
            0x02 => "Account blocked",
            0x03 => "Invalid password",
            0xFE => "Account idle",
            0xFF => "Communication error",
            _ => "Login rejected",
        };
        Ok(vec![
            message(MsgType::Error, format!("{message_text} (0x{reason:02X})")),
            HandlerOutput::Requests(vec![Request::Disconnect(reason.into())]),
        ])
    }
}

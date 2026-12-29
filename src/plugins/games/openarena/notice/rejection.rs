use async_trait::async_trait;

use super::types::read_text;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::openarena::Session;

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        // The connectionless prefix and ASCII command were consumed by the reader. Any
        // remaining text is the diagnostic shown to the joining player.
        let text = read_text(packet)?;
        let ctx = context.read().await;
        let session = Session::get(&ctx)?;
        // PRINT and DISCONNECT can reject a handshake. Once connected, only an
        // in-channel server command may end the session.
        if !session.connected() {
            return Ok(session
                .clone()
                .reject(format!("OpenArena: {}", text.trim())));
        }
        Ok(vec![])
    }
}

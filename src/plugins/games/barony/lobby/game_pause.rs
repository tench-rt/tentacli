use async_trait::async_trait;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;
use crate::plugins::games::barony::lobby::Slot;

// GPPU requests a gameplay preferences update. The v5.0.2 receiver calls
// gameplayPreferences[clientnum].sendToServer() in net.cpp. PAUS and UNPS carry pause
// changes.
pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        frame::unpack(packet, Slot::unpack)?;
        Ok(vec![])
    }
}

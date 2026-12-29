use async_trait::async_trait;

use super::types::MessageText as Incoming;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;

// Menus.infoMessage uses the whole string as dialog text. Unlike a popup, this message
// carries no placement or timeout.
pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        Incoming::unpack(packet)?;
        decode::describe(packet, context, None).await
    }
}

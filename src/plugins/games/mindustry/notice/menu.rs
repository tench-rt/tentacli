use async_trait::async_trait;

use super::types::Menu as Incoming;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;

// Menus.newMenuDialog numbers the non-null options in row order. The option table after this
// prefix remains visible in hex.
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

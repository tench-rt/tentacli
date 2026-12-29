use async_trait::async_trait;

use crate::client::SharedContext;
use crate::client::prelude::*;

// NetClient.entitySnapshot reads a shared count and byte length. Each sync ID and class ID
// precede a writeSync body with no length of its own. Stop at an unsupported class.
pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        super::types::read_rows(packet, context, false).await
    }
}

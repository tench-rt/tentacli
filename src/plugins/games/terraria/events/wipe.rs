use async_trait::async_trait;

use crate::client::SharedContext;
use crate::client::prelude::*;

// Empty notification to clear the invasion entities (DD2Event.WipeEntities).

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        _: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        Ok(vec![])
    }
}

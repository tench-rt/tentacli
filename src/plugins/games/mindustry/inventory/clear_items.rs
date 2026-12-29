use async_trait::async_trait;

use super::types::Clear as Incoming;
use crate::client::SharedContext;
use crate::client::prelude::*;

// ClearItemsCallPacket empties every item stack at Tile.pos. Stored liquids are unaffected.
pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        Incoming::unpack(packet)?;
        super::stacks::apply(packet, context).await
    }
}

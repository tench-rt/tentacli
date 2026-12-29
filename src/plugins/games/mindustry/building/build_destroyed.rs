use async_trait::async_trait;

use super::types::Remove as Incoming;
use crate::client::SharedContext;
use crate::client::prelude::*;

// BuildDestroyedCallPacket still carries the packed tile of the building after its removal.
pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let t = Incoming::unpack(packet)?;
        super::changes::change(packet, context, t.tile, None, true).await
    }
}

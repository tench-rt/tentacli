use async_trait::async_trait;

use crate::client::SharedContext;
use crate::client::prelude::*;

// TypeIO.writeUnitContainer emits a sync ID and class byte without a snapshot header. The
// class selects the rest of the record.
pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        super::types::read_rows(packet, context, true).await
    }
}

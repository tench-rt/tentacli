use async_trait::async_trait;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::entity::Reference;
use crate::plugins::games::barony::frame;

// BELI names the hidden item released by a bell. The client reveals that entity and supplies
// the initial motion locally.
pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        frame::unpack(packet, Reference::unpack)?;
        Ok(vec![])
    }
}

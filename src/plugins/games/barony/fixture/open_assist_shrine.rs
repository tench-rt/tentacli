use async_trait::async_trait;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::entity::Reference;
use crate::plugins::games::barony::frame;

// ASSO identifies the assist shrine by its level UID. The receiving client supplies the
// player context.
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

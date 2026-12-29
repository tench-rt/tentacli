use async_trait::async_trait;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::entity::Reference;
use crate::plugins::games::barony::frame;

// BREK carries the UID of the released item. The broken object and the launch velocity are
// absent from this frame.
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

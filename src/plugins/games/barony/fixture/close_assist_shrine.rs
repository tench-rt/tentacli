use async_trait::async_trait;

use super::types::Interaction;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

// ASCL carries the interacting player slot followed by the assist shrine UID. Its open
// message carries only the UID.
pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        frame::unpack(packet, Interaction::unpack)?;
        Ok(vec![])
    }
}

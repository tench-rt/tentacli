use async_trait::async_trait;

use super::types::Interaction;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

// LKEY pairs a player slot with a wall lock UID. The result of checking for a key comes back
// separately in OKEY.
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

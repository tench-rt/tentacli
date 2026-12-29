use async_trait::async_trait;

use super::types::Reference;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

// ENTD removes the entity identified by Reference.uid. Late ENTU updates for that ID must not
// bring the entity back.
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

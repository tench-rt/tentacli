use async_trait::async_trait;

use super::types::BuildingSpawn as Incoming;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;

// LandingPad.landingPadLanded locates the pad at this packed position. The delivery contents
// are determined by the pad state.
pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        Incoming::unpack(packet)?;
        decode::describe(packet, context, None).await
    }
}

use async_trait::async_trait;

use super::types::Marker as Incoming;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;

// UpdateMarkerTextureCallPacket.write sends the existing marker ID, then a TypeIO tag that
// selects the texture argument format.
pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        Incoming::unpack(packet)?;
        decode::describe(packet, context, Some("texture")).await
    }
}

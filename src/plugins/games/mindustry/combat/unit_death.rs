use async_trait::async_trait;

use super::types::UnitDeath as Incoming;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;

// Units.unitDeath records this four-byte ID so a late snapshot cannot bring the unit back.
pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        Incoming::unpack(packet)?;
        decode::remove(packet, context, "object_id", "Unit", "destroyed").await
    }
}

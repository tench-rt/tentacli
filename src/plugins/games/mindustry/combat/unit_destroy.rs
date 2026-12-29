use async_trait::async_trait;

use super::types::UnitDeath as Incoming;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;

// Units.unitDestroy looks up the raw sync ID in Groups.unit. There is no TypeIO unit tag.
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

use async_trait::async_trait;

use super::types::UnitRemoved as Incoming;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;

// UnitEnvDeathCallPacket carries just a tagged reference to a unit that cannot survive in the
// current environment.
pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        Incoming::unpack(packet)?;
        decode::remove(packet, context, "unit_id", "Unit", "destroyed").await
    }
}

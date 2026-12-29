use async_trait::async_trait;

use super::types::Clock;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;

// The client sends its current time as a Java long. NetClient.ping returns that same
// timestamp in PING_RESPONSE for a round-trip measurement.
pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        Clock::unpack(packet)?;
        decode::describe(packet, context, None).await
    }
}

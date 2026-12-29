use async_trait::async_trait;

use super::types::Clock;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;

// Clock.time_ms is the original client timestamp. NetClient.pingResponse subtracts it from
// the local clock to obtain elapsed milliseconds.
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

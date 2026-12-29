use async_trait::async_trait;

use super::super::processors::{Inspect, SharedLayout, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{Fields, layout};

// The sequence byte pairs the messages. The 32-bit millisecond tick counter wraps, so compare
// samples using the same clock.
pub(super) struct Handler;

impl SharedLayout for Handler {
    fn fields(&self, f: &mut Fields, _: u8, _: bool) -> anyhow::Result<()> {
        f.alias("ticks_ms", "ticks");
        layout!(f, sequence: u8, ticks_ms: u32);
        Ok(())
    }
}

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let config = Config::shared(&*context.read().await)?.clone();
        self.decode(packet, &config)?;
        observe(packet, context, &config).await
    }
}

use async_trait::async_trait;

use super::super::processors::{Inspect, SharedLayout, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) struct Handler;

impl SharedLayout for Handler {
    fn fields(&self, f: &mut Fields, _: u8, _: bool) -> anyhow::Result<()> {
        layout!(
            f,
            // Keep the two leading marker bytes separate from the tile definition ID.
            resource_marker: marker(2),
            tile: u16,
            // Each resource description takes a full 128-byte slot. An early terminator
            // leaves padding until the next boundary.
            resource: fixed(128),
            food: fixed(128),
            shelter: fixed(128),
            desire: fixed(128),
            production: fixed(128),
            // Consumer and producer are independent, four-byte boolean fields.
            consumer: bool_field(4),
            producer: bool_field(4)
        );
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

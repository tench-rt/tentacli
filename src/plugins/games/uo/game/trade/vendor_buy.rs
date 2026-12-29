use async_trait::async_trait;

use super::super::processors::{Inspect, SharedLayout, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) struct Handler;

impl SharedLayout for Handler {
    fn fields(&self, f: &mut Fields, _: u8, _: bool) -> anyhow::Result<()> {
        // Destination merchant. The one-byte flags field precedes the list and is not an item
        // count.
        f.u32("vendor")?;
        f.u8("flags")?;
        // Each seven-byte purchase row names the vendor inventory layer, stock serial and
        // quantity requested.
        f.records("items", 7, |f| {
            layout!(f, layer: u8, serial: u32, amount: u16);
            Ok(())
        })?;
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

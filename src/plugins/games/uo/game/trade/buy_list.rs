use async_trait::async_trait;

use super::super::processors::{Inspect, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{self, layout};

pub(super) struct Handler;

impl Inspect for Handler {
    fn decode(&self, packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
        protocol::read(packet, |f, _| {
            // ServUO VendorBuyList sends the buy-pack serial here. VendorSellList uses the
            // merchant serial instead.
            f.u32("vendor")?;
            // Rows correspond to stock in display order. Each carries a 32-bit unit price and
            // a one-byte-length description, without an item serial.
            let count = f.count("count", 1, "items")?;
            f.list("items", count, |f| {
                layout!(f, price: u32, description: text8);
                Ok(())
            })?;
            Ok(())
        })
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

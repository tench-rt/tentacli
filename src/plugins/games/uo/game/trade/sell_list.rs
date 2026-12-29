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
            // Merchant accepting the sale. The following two-byte count covers the offered
            // item rows.
            f.u32("vendor")?;
            let count = f.count("count", 2, "items")?;
            f.list("items", count, |f| {
                layout!(
                    f,
                    // Instance in the player inventory, followed by its art and hue for the
                    // sales list.
                    serial: u32,
                    graphic: u16,
                    hue: u16,
                    amount: u16,
                    // Unit price offered by the merchant. amount is the number available to
                    // sell.
                    price: u16,
                    name: text16
                );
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

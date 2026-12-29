use async_trait::async_trait;

use super::super::processors::{Inspect, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol;

pub(super) struct Handler;

impl Inspect for Handler {
    fn decode(&self, packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
        protocol::read(packet, |f, _| {
            // The byte selects a ten-second retry window. Step 1 spans 0 to 10 seconds, and
            // step 0 must not wrap below zero.
            let delay = u16::from(f.u8("delay_steps")?);
            f.derived_from(
                "minimum_seconds",
                "delay_steps",
                delay.saturating_sub(1) * 10,
            );
            f.derived_from("maximum_seconds", "delay_steps", delay * 10);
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

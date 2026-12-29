use async_trait::async_trait;

use super::super::processors::{Inspect, observe};
use super::types::trajectory;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{self, layout};

pub(super) struct Handler;

impl Inspect for Handler {
    fn decode(&self, packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
        protocol::read(packet, |f, _| {
            trajectory(f)?;
            // The common effect is followed by the same tint and blend mode as a hued effect.
            layout!(f, hue: u32, render_mode: u32);
            layout!(
                f,
                // Particle IDs for travel and impact, followed by the impact sound ID.
                effect: u16,
                explosion: u16,
                explosion_sound: u16,
                // Attachment entity and layer for the particle system, separate from the
                // trajectory endpoints.
                serial: u32,
                layer: u8,
                // Keep the final two bytes as one word. Their use is unconfirmed here.
                unknown: u16
            );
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

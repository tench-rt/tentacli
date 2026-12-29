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
            // Editor operation applied to the placement identified below.
            action: u8,
            // Absolute tile coordinates precede the art ID. Only Z uses a signed byte.
            x: u16,
            y: u16,
            graphic: u16,
            z: i8,
            // Palette override for this placement. Hue zero preserves the artwork.
            hue: u16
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

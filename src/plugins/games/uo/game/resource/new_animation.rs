use async_trait::async_trait;

use super::super::processors::{Inspect, SharedLayout, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) struct Handler;

impl SharedLayout for Handler {
    fn fields(&self, f: &mut Fields, _: u8, _: bool) -> anyhow::Result<()> {
        f.alias("frame_interval_steps", "interval");
        f.alias("start_interval_steps", "start");
        layout!(
            f,
            // Animated tile index. The following AnimData frame offset table reserves all 64
            // entries.
            tile: u32,
            frames: bytes(64),
            reserved: u8,
            // Number of active frame offsets, even though the entire table was transmitted.
            count: u8,
            // Frame spacing and initial delay are animation steps. Neither byte is a
            // millisecond timestamp.
            frame_interval_steps: u8,
            start_interval_steps: u8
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

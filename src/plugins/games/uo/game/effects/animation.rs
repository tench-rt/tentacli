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
            layout!(
                f,
                // Mobile supplying the animation set. action selects a sequence from that
                // set.
                serial: u32,
                action: u16,
                // Frame count and repeat count. The separate repeat switch decides whether to
                // loop.
                frames: u16,
                repeats: u16,
                // Reverse playback order independently of whether the sequence repeats.
                reverse: boolean,
                repeat: boolean
            );
            // ClassicUO adds (steps + 1) base intervals to the initial 80 ms.
            let steps = u32::from(f.u8("frame_delay_steps")?);
            f.derived_from(
                "classicuo_frame_interval_ms",
                "frame_delay_steps",
                (steps + 2) * 80,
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

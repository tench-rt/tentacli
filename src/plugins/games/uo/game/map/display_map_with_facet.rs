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
                // Map item serial used by later pin edits. The graphic selects the window
                // frame.
                serial: u32,
                graphic: u16,
                // Map rectangle in world tile coordinates, ordered left, top, right, bottom.
                left: u16,
                top: u16,
                right: u16,
                bottom: u16,
                // Width and height of the rendered chart in pixels (ClassicUO DisplayMap).
                width: u16,
                height: u16
            );
            // 0xF5 appends the world facet to the original chart layout. Identical
            // coordinates can represent different terrain on different facets.
            f.u16("map")?;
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

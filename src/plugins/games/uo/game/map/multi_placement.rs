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
                // The standard targeting prefix contains the cursor kind, echoed request ID
                // and intent. Preserve its eleven reserved bytes.
                kind: u8,
                cursor: u32,
                flags: u8,
                reserved: reserved(11),
                // Multi artwork to preview, such as a house. The three offsets move the
                // preview relative to the selected tile and elevation.
                multi: u16,
                offset_x: i16,
                offset_y: i16,
                offset_z: i16
            );
            // The longer variant appends a color word and two bytes of padding.
            if f.has("hue") {
                layout!(f, hue: u16, padding: skip(2));
            }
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

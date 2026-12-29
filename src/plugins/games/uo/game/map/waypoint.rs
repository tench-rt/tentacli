use async_trait::async_trait;

use super::super::processors::{Inspect, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{self, Text, layout};

pub(super) struct Handler;

impl Inspect for Handler {
    fn decode(&self, packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
        protocol::read(packet, |f, _| {
            // Waypoint key and world position. The map byte chooses the facet containing that
            // tile.
            layout!(
                f,
                serial: u32,
                x: u16,
                y: u16,
                z: i8,
                map: u8,
                // Marker category. ignore_object occupies two bytes even though it represents a
                // boolean.
                kind: u16,
                ignore_object: bool_field(2),
                // Cliloc number for the caption followed by a UTF-16LE name in the rest of the
                // packet.
                localized_text_id: u32,
                name: remainder_text(Text::Little)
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

use async_trait::async_trait;

use super::super::processors::{Inspect, SharedLayout, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::inspection::masks;
use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) struct Handler;

impl SharedLayout for Handler {
    fn fields(&self, f: &mut Fields, _: u8, _: bool) -> anyhow::Result<()> {
        layout!(
            f,
            // Index of a shared tile definition. Editing it can affect every placement with
            // this graphic.
            tile: u16,
            // Legacy four-byte TileData flags. The TILE table labels properties such as
            // surface, wet and impassable.
            flags: mask(4, masks::TILE),
            // Per-tile attributes. The quality slot is also used for the equipment layer on
            // wearable art.
            weight: u8,
            quality: u8,
            // Retain the intervening fields even where their editor meaning is unverified.
            // They fix the offsets of the animation and name.
            reserved: u16,
            unknown: u8,
            quantity: u8,
            // Animation art reference for the tile. The hue slot here is only a byte.
            animation: u16,
            unknown2: u8,
            hue: u8,
            unknown3: u8,
            value: u8,
            // Vertical extent of the artwork in map elevation units, followed by its
            // fixed-size tile name.
            height: u8,
            name: fixed(20)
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

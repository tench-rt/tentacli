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
            // Both region strings occupy 40 bytes including any trailing padding.
            name: fixed(40),
            reserved: u32,
            // Rectangle origin in tiles, followed by width and height in tiles.
            x: u16,
            y: u16,
            width: u16,
            height: u16,
            // Signed lower and upper elevations bound the region vertically.
            z_min: i16,
            z_max: i16,
            description: fixed(40),
            // Separate local asset IDs for ambient sound, region music and the nighttime
            // sound.
            sound: u16,
            music: u16,
            night_sound: u16,
            // The one-byte dungeon marker occupies its own field before the region light
            // setting.
            dungeon: boolean,
            light: u16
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

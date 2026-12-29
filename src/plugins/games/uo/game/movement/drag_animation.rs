use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use super::super::processors::{Inspect, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Base art for the moving stack. This animation does not supply an item serial.
    graphic: u16,
    // Signed adjustment to the art index.
    offset: i8,
    // Palette selector from hues.mul. Zero keeps the original artwork colors.
    hue: u16,
    // Quantity drawn moving together.
    amount: u16,
    // Object at the start of the drag path.
    source: u32,
    // Start point in map tiles with signed elevation.
    source_x: u16,
    source_y: u16,
    source_z: i8,
    // Object at the end of the drag path.
    target: u32,
    // Destination coordinates for the animation. Inventory ownership changes separately.
    target_x: u16,
    target_y: u16,
    target_z: i8,
}

pub(super) struct Handler;

impl Inspect for Handler {
    fn decode(&self, packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
        Incoming::unpack(packet).map(drop)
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

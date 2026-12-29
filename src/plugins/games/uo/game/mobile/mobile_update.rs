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
    // Serial of the affected mobile, a player or creature. Its body ID may change while this
    // serial stays the same.
    serial: u32,
    // Body ID selects the mobile model and its animation set.
    body: u16,
    // Adjustment to the base body graphic. It is separate from signed map elevation.
    body_offset: i8,
    // Palette selector from hues.mul. Zero keeps the original artwork colors.
    hue: u16,
    // Mobile flags. 0x01 paralyzed, 0x02 female, 0x04 flying (poisoned before 7.0), 0x08
    // yellow bar, 0x10 ignore mobiles, 0x40 war mode, 0x80 hidden.
    flags: u8,
    // Absolute map X/Y in tiles. The Z byte comes after the facing direction.
    x: u16,
    y: u16,
    // ClassicUO UpdatePlayer reads this intervening word as serverID.
    reserved: u16,
    // Bits 0..2 select the compass heading (0 north, clockwise). Bit 7 is the running flag.
    direction: u8,
    // Signed elevation at the reported tile.
    z: i8,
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

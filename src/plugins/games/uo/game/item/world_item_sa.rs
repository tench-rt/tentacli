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
    // ServUO WorldItemSA writes 1 here for the single entry. The 0xF7 wrapper has its own
    // independent count.
    count: u16,
    // ServUO uses 0 for ordinary art, 2 for a multi such as a house and 3 for a damageable
    // item in WorldItemHS.
    object_type: u8,
    // Serial of this item instance. Other items can share its art ID.
    serial: u32,
    // Art ID interpreted according to object_type.
    graphic: u16,
    // Extra art variation byte, always present in this layout.
    graphic_offset: u8,
    // Quantity in the visible stack.
    amount: u16,
    // ServUO writes the same amount twice. Expose both values for shard comparisons.
    amount_copy: u16,
    // Map X/Y in tiles, followed by signed Z elevation.
    x: u16,
    y: u16,
    z: i8,
    // ServUO writes Item.Light here. ClassicUO UpdateItemSA reads the same byte as direction.
    light: u8,
    // Palette selector from hues.mul. Zero keeps the original artwork colors.
    hue: u16,
    // Item.GetPacketFlags uses 0x80 for invisible and 0x20 for movable or forced properties.
    flags: u8,
    // Optional final word in the High Seas extension. The shorter SA record ends at flags.
    #[br(try)]
    reserved: Option<u16>,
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

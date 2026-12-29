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
    // Serial of this item instance. Other items can share its art ID.
    serial: u32,
    // Equipment art ID for this item.
    graphic: u16,
    // Signed variation added to the equipment graphic.
    graphic_offset: i8,
    // Equipment slot on the wearer. For example, 1 is the one-handed weapon slot and 6 is the
    // head slot.
    layer: u8,
    // Serial of the mobile wearing this item. The same layer can belong to many wearers.
    owner: u32,
    // Palette selector from hues.mul. Zero keeps the original artwork colors.
    hue: u16,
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

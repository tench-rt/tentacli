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
    // World serial of the character entering play. Later mobile updates refer back to this
    // value.
    serial: u32,
    // ServUO LoginConfirm emits a zero word before the model ID.
    reserved: u32,
    // Body ID selects the mobile model and its animation set.
    body: u16,
    // Initial tile location. Z occupies a signed short here, unlike the byte used in step
    // corrections.
    x: u16,
    y: u16,
    z: i16,
    // Bits 0..2 select the compass heading (0 north, clockwise). Bit 7 is the running flag.
    direction: u8,
    // ServUO emits zero here and a four-byte -1 in the following skipped word.
    unknown: u8,
    #[serde(flatten)]
    skip: crate::plugins::games::uo::fields::Skip<4>,
    // Map origin X/Y. ServUO writes two zero words before the facet dimensions.
    map_x: u16,
    map_y: u16,
    // Map extent in tile columns and rows, independent of the client viewport.
    map_width: u16,
    map_height: u16,
    // Trailing six bytes after the dimensions. They have no displayed meaning in this layout.
    #[serde(flatten)]
    skip2: crate::plugins::games::uo::fields::Skip<6>,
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

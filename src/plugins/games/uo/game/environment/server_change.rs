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
    // Destination X/Y on the new map, in tiles.
    x: u16,
    y: u16,
    // Signed elevation. ServUO.ServerChange emits a full 16-bit value here.
    z: i16,
    // One byte between the position and the map rectangle. ServUO writes zero.
    reserved: u8,
    // Rectangle origin, independent of the player's destination. ServUO uses (0, 0).
    map_x: u16,
    map_y: u16,
    // Width and height are extents in tiles, taken from the destination Map.
    map_width: u16,
    map_height: u16,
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

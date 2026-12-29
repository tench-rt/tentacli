use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // Liquid amount is a fill level from 0 to 255. Types 0..3 select
    // water, lava, honey or shimmer, independently of the tile material.
    tile_x: i16,
    tile_y: i16,
    amount: u8,
    liquid_type: u8,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let incoming = Incoming::unpack(packet)?;
        objects::record(packet, context, |world, row| {
            let key = Key::Tile(incoming.tile_x, incoming.tile_y);
            if world.get(key).is_some() {
                world.update(key, row);
            } else {
                world.reference(key, row);
            }
        })
        .await
    }
}

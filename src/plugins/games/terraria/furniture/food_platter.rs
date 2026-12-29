use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::catalog;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // SendData targets the food platter by tile coordinates, before
    // TileEntitySharing identifies the corresponding entity.
    tile_x: i16,
    tile_y: i16,
    item_type: i16,
    prefix: u8,
    stack: i16,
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
            row["item_name"] = catalog::item(incoming.item_type).into();
            world.reference(Key::Tile(incoming.tile_x, incoming.tile_y), row);
        })
        .await
    }
}

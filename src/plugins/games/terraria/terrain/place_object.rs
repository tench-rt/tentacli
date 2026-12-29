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
    // Multi-tile object anchor, TileID and placement variant. Direction
    // encodes left as zero and right as one, with a signed random style.
    tile_x: i16,
    tile_y: i16,
    tile_type: u16,
    style: i16,
    alternate: u8,
    random: i8,
    direction: u8,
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
            let (x, y) = (incoming.tile_x, incoming.tile_y);
            row["name"] = format!("{} at ({x}, {y})", catalog::tile(incoming.tile_type)).into();
            world.update(Key::Tile(x, y), row);
        })
        .await
    }
}

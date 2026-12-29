use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // MultiToolMode applies the selected wire colors or cutter to the
    // path between these two tile coordinates.
    tile_x: i16,
    tile_y: i16,
    end_x: i16,
    end_y: i16,
    mode: u8,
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
            world.reference(Key::Tile(incoming.tile_x, incoming.tile_y), row);
            world.participant(Key::Tile(incoming.end_x, incoming.end_y), row);
        })
        .await
    }
}

use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // Action 1 unlocks a chest, 2 unlocks a door, 3 locks a chest.
    action: u8,
    tile_x: i16,
    tile_y: i16,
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
            row["opcode_meaning"] = match incoming.action {
                1 => "Unlock chest",
                2 => "Unlock door",
                3 => "Lock chest",
                _ => "Lock update",
            }
            .into();
            world.update(Key::Tile(incoming.tile_x, incoming.tile_y), row);
        })
        .await
    }
}

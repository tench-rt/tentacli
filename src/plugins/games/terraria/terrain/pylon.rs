use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // 0 announces a pylon, 1 removes it and 2 requests teleportation.
    // Coordinates address the pylon tile rather than its TileEntity ID.
    action: u8,
    tile_x: i16,
    tile_y: i16,
    pylon_type: u8,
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
            row["opcode_meaning"] = match incoming.action {
                0 => "Register pylon",
                1 => "Remove pylon",
                2 => "Request teleport",
                _ => "Pylon update",
            }
            .into();
            match incoming.action {
                0 => {
                    row["name"] = format!(
                        "Pylon {} at ({}, {})",
                        incoming.pylon_type, incoming.tile_x, incoming.tile_y
                    )
                    .into();
                    world.update(key, row);
                }
                1 => world.remove(key, row, true),
                _ => world.reference(key, row),
            }
        })
        .await
    }
}

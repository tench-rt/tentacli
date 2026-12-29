use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // Action selects door, trapdoor or tall gate. Direction 0 = left, 1 = right.
    action: u8,
    tile_x: i16,
    tile_y: i16,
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
            let kind = match incoming.action {
                0 | 1 => "Door",
                2 | 3 => "Trapdoor",
                4 | 5 => "Tall gate",
                _ => "Door mechanism",
            };
            row["opcode_meaning"] = match incoming.action {
                0 => "Open door",
                1 => "Close door",
                2 | 3 => "Shift trapdoor",
                4 => "Open tall gate",
                5 => "Close tall gate",
                _ => "Door update",
            }
            .into();
            let key = Key::Tile(incoming.tile_x, incoming.tile_y);
            if world.get(key).is_none() {
                row["name"] =
                    format!("{kind} at ({}, {})", incoming.tile_x, incoming.tile_y).into();
            }
            world.update(key, row);
        })
        .await
    }
}

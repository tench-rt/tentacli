use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // Actions 0/2/4 place a chest, dresser or second chest tile family.
    // The following odd value destroys it. -1 signals a failed placement.
    action: u8,
    tile_x: i16,
    tile_y: i16,
    style: i16,
    chest_index: i16,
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
                0 | 4 => "Place chest",
                1 | 5 => "Destroy chest",
                2 => "Place dresser",
                3 => "Destroy dresser",
                _ => "Chest update",
            }
            .into();
            if let Ok(slot) = u16::try_from(incoming.chest_index) {
                let key = Key::Chest(slot);
                if incoming.action & 1 == 0 {
                    let kind = if incoming.action == 2 {
                        "Dresser"
                    } else {
                        "Chest"
                    };
                    row["name"] =
                        format!("{kind} at ({}, {})", incoming.tile_x, incoming.tile_y).into();
                    world.update(key, row);
                } else {
                    world.remove(key, row, true);
                }
            } else {
                row["failed"] = true.into();
                world.reference(Key::Tile(incoming.tile_x, incoming.tile_y), row);
            }
        })
        .await
    }
}

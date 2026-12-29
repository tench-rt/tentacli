use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::fields::Text;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // A server name update includes both the chest slot and tile position.
    chest_slot: u16,
    tile_x: i16,
    tile_y: i16,
    chest_name: Text,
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
            let name = &incoming.chest_name.0;
            row["name"] = if name.trim().is_empty() {
                format!("Chest at ({}, {})", incoming.tile_x, incoming.tile_y)
            } else {
                name.clone()
            }
            .into();
            world.update(Key::Chest(incoming.chest_slot), row);
        })
        .await
    }
}

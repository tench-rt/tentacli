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
    // Index in Main.item, independent of inventory slots and the item type.
    // Instanced drops (90) use the same record as ordinary world items (21).
    item_slot: u16,
    // World pixels, followed by pixels per tick.
    x: f32,
    y: f32,
    velocity_x: f32,
    velocity_y: f32,
    stack: i16,
    prefix: u8,
    // PC 329 adds optional shimmer (bit 2) and enemy pickup delay (bit 3).
    flags: u8,
    item_type: i16,
    #[br(if(flags & 4 != 0))]
    shimmered: Option<u8>,
    #[br(if(flags & 4 != 0))]
    shimmer_time: Option<f32>,
    #[br(if(flags & 8 != 0))]
    enemy_delay_ticks: Option<u8>,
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
            let key = Key::Item(incoming.item_slot);
            if incoming.item_type == 0 || incoming.stack <= 0 {
                world.remove(key, row, false);
            } else {
                if world.get(key).is_some_and(|item| {
                    item["item_type"].is_number() && item["item_type"] != incoming.item_type
                }) {
                    world.forget(key);
                }
                row["name"] = catalog::item(incoming.item_type).into();
                world.update(key, row);
            }
        })
        .await
    }
}

use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Liquid {
    // NetLiquidModule packs X in the high 16 bits of a little-endian i32.
    // The full Y word therefore precedes X in the body.
    tile_y: i16,
    tile_x: i16,
    amount: u8,
    liquid_type: u8,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // One count for all changes. Each entry has two tile indices and two bytes.
    // Deduct the five-byte module header and the count from the maximum frame.
    #[br(assert(usize::from(count) <= (usize::from(u16::MAX) - 7) / 6))]
    count: u16,
    #[br(count = count)]
    liquids: Vec<Liquid>,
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
        objects::record(packet, context, |world, data| {
            if let Some(rows) = data["liquids"].as_array_mut() {
                for (row, change) in rows.iter_mut().zip(incoming.liquids) {
                    let key = Key::Tile(change.tile_x, change.tile_y);
                    row["fluid"] = ["Water", "Lava", "Honey", "Shimmer"]
                        .get(usize::from(change.liquid_type))
                        .copied()
                        .unwrap_or("Liquid")
                        .into();
                    // Surface flow is frequent. Only enrich a tile already in view
                    // rather than retaining the entire ocean in Object Observer.
                    if world.get(key).is_some() {
                        world.update(key, row);
                    } else {
                        world.reference(key, row);
                    }
                }
            }
        })
        .await
    }
}

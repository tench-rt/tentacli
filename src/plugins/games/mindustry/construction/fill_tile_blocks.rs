use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;

// FillTileBlocksCallPacket describes the area by corners. SetMapArea uses width and height.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // First corner in tile coordinates. The second corner is inclusive on both axes
    // (Tile.java).
    x: i32,
    y: i32,
    x2: i32,
    y2: i32,
    // Replacement block type for the entire rectangle.
    block: u16,
    // Server-assigned team ID for the new block.
    team: u8,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let update = Incoming::unpack(packet)?;
        super::terrain::change(packet, context, move |terrain| {
            terrain.fill(update.x, update.y, update.x2, update.y2, |tile| {
                tile.block = update.block;
            });
        })
        .await
    }
}

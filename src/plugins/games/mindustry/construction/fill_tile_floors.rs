use async_trait::async_trait;

use super::types::FillTiles as Incoming;
use crate::client::SharedContext;
use crate::client::prelude::*;

// Tile.fillTileFloors applies the final block ID to the floor layer, including the last row
// and column of the rectangle.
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
                tile.floor = update.block;
            });
        })
        .await
    }
}

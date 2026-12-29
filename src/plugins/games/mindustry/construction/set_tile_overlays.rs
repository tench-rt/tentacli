use async_trait::async_trait;

use super::types::Terrain as Incoming;
use crate::client::SharedContext;
use crate::client::prelude::*;

// Tile.setTileOverlays expects an OverlayFloor ID once, then the list of affected cells. The
// overlay is independent of each base floor.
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
            for pos in update.positions {
                if let Some(tile) = terrain.tile_mut(pos) {
                    tile.overlay = update.block;
                }
            }
        })
        .await
    }
}

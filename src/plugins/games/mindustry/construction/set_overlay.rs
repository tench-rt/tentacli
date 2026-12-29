use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Packed tile position (Point2.pack). X occupies the high 16 bits, Y the low 16.
    tile: u32,
    // Content ID for the overlay layer. The base terrain at this tile stays in place.
    overlay: u16,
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
            if let Some(tile) = terrain.tile_mut(update.tile) {
                tile.overlay = update.overlay;
            }
        })
        .await
    }
}

use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;

// SetTileCallPacket uses the air block (ID 0) to clear a tile.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Packed tile position (Point2.pack). X occupies the high 16 bits, Y the low 16.
    tile: u32,
    // Block content ID from the map content table. An ID selects a type, a tile selects an
    // instance.
    block: u16,
    // Server-assigned team ID for the new block.
    team: u8,
    // Block orientation in quarter turns, normally 0..3.
    rotation: i32,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let t = Incoming::unpack(packet)?;
        super::changes::change(packet, context, t.tile, Some(t.block), t.block == 0).await
    }
}

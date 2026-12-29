use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Column and row shared by the floor, obstacle and ceiling layers.
    tile_x: u16,
    tile_y: u16,
    // Tile attribute bits to enable on the selected layer (OR in net.cpp, MAPT).
    flags_set: u32,
    // Bits to clear after setting the first mask. A bit in both masks ends up clear.
    flags_removed: u32,
    // Index within the cell, 0 = floor, 1 = obstacle, 2 = ceiling.
    layer: u8,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        frame::unpack(packet, Incoming::unpack)?;
        Ok(vec![])
    }
}

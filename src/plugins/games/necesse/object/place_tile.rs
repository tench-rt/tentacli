use crate::client::prelude::*;
use binrw::BinRead;
use serde::Serialize;

// PlaceTile uses a 32-bit tile ID. The later ChangeTile delta uses 16 bits.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    level_hash: i32,
    slot: u8,
    tile_id: i32,
    tile_x: i32,
    tile_y: i32,
}

pub(super) struct Handler;

#[async_trait::async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: crate::client::SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        Incoming::unpack(packet)?;
        Ok(Vec::new())
    }
}

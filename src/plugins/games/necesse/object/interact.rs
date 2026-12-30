use crate::client::prelude::*;
use binrw::BinRead;
use serde::Serialize;

// The slot identifies the interacting player. The tile is on the map selected by
// the hash.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    level_hash: i32,
    slot: u8,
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

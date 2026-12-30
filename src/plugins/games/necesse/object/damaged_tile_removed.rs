use crate::client::prelude::*;
use binrw::BinRead;
use serde::Serialize;

// This clears the shared damage record on the current level. The structures may
// still be standing.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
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

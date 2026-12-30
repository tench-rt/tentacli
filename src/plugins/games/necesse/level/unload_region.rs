use crate::client::prelude::*;
use binrw::BinRead;
use serde::Serialize;

// A region address counts 16-tile units. Negative coordinates are valid.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    level_hash: i32,
    region_x: i32,
    region_y: i32,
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

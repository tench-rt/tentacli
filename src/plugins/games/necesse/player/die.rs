use crate::client::prelude::*;
use binrw::BinRead;
use serde::Serialize;

// The server supplies a respawn delay in milliseconds.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    slot: u8,
    respawn_ms: i32,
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

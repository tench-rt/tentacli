use crate::client::prelude::*;
use binrw::BinRead;
use serde::Serialize;

// Only the local settlement record is removed. Individual structures have separate
// update packets.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    settlement_uid: i32,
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

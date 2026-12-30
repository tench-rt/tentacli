use crate::client::prelude::*;
use binrw::BinRead;
use serde::Serialize;

// This is the last combat timestamp in world milliseconds. A refresh need not
// cause damage.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    mob_uid: i32,
    last_combat_ms: i64,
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

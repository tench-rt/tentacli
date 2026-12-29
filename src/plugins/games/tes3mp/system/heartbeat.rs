use crate::client::{SharedContext, prelude::*};
use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Heartbeat {
    // CrabNet Time is a 64-bit millisecond clock in the release build.
    ping_ms: u64,
    #[br(try)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pong_ms: Option<u64>,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        Heartbeat::unpack(packet)?;
        Ok(vec![])
    }
}

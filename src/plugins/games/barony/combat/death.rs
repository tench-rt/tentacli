use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::fields::HexTail;
use crate::plugins::games::barony::frame;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // KilledBy selector for the following variant. MONSTER can carry a custom name.
    killer_type: u32,
    // Preserve the cause-specific bytes. The MONSTER branch starts with a name length and a
    // 32-bit monster type (net.cpp, UDIE).
    #[serde(skip_serializing_if = "HexTail::is_empty")]
    payload_hex: HexTail,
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

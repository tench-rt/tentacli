use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::fields::Text;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Server-supplied diagnostic encoded as nullable TypeIO text. This form has no reason
    // code on the wire.
    reason: Text,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let reason = Incoming::unpack(packet)?.reason.0.unwrap_or_default();
        // Free-form KickCallPacket has no ordinal. Reserve 255 locally.
        Ok(super::types::disconnect(255, &reason))
    }
}

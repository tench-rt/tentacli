use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;
use crate::plugins::games::mindustry::fields::Text;

// Only report the server's proposed destination. A remote CONNECT RPC
// must never redirect the observer or send its identity to another address.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Proposed destination host name or address from the server.
    host: Text,
    // Destination port serialized as a Java int, so all four bytes belong to it.
    port: i32,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        Incoming::unpack(packet)?;
        decode::describe(packet, context, None).await
    }
}

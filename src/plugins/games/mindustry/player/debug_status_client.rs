use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;

// DebugStatusClientCallPacket reports the last accepted snapshot ID. It is not a unit update.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // NetServer.logClientStatus bits 0..3 mean disconnected, connected, added to the world
    // and begun connecting. Each is tested independently.
    flags: i32,
    // Last clientSnapshot ID accepted by the host for this connection. The server sends it
    // back on both transports.
    last_snapshot: i32,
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

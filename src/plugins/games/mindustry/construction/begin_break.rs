use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;
use crate::plugins::games::mindustry::unit::Reference;

// BeginBreakCallPacket sends two 32-bit tile coordinates. A completed removal uses a packed tile.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Builder removing the structure. A zero TypeIO tag denotes no unit.
    unit: Reference,
    // Team responsible for the deconstruction plan.
    team: u8,
    // Grid column and row of the plan. Each coordinate occupies a separate word.
    x: i32,
    y: i32,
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

use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;

// TypeIO.writeClientPlans can omit rotation depending on the block. The plan tail stays in hex.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // PlayerComp.handlePreviewPlans appends chunks with the same group ID and discards late
    // chunks from older groups.
    group_id: i32,
    // Number of preview plans in this chunk. TypeIO.writeClientPlans encodes a missing list
    // as zero.
    plan_count: u16,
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

use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;

// TypeIO.writeClientPlans conditionally includes rotation by block type. Keep variable plan bytes opaque.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Player whose planned placements are being previewed by other clients.
    player_id: i32,
    // Chunks from one preview share this number. Group IDs are tracked per player.
    group_id: i32,
    // Number of plan entries, independent of how many bytes the optional rotations add.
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

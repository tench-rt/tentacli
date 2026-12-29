use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;
use crate::plugins::games::mindustry::unit::Reference;

// PickedUnitPayloadCallPacket writes the carrier first and the picked unit second, each with a tag.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Carrier gaining cargo. This reference remains in the world.
    unit: Reference,
    // Unit moving into the carrier. Its ID is independent of the carrier ID.
    target: Reference,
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
        // PayloadComp.pickup removes the target from Groups.unit. The carrier
        // keeps its sync ID and remains in the world.
        decode::remove(packet, context, "target_id", "Unit", "picked_up").await
    }
}

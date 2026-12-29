use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;
use crate::plugins::games::mindustry::unit::Reference;

// PickedBuildPayloadCallPacket uses a tagged carrier and a packed tile for the picked building.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Carrier receiving the payload.
    unit: Reference,
    // Building at the packed position. The on_ground flag selects what is taken from it.
    tile: u32,
    // True picks up the placed building itself. False takes the payload stored inside
    // (InputHandler.pickedBuildPayload).
    on_ground: u8,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let pickup = Incoming::unpack(packet)?;
        // InputHandler.pickedBuildPayload removes the ground tile even when
        // the carrier is hidden by fog. Taking stored cargo keeps the source.
        if pickup.on_ground != 0 {
            decode::remove(packet, context, "building_id", "Building", "picked_up").await
        } else {
            let mut out = decode::describe(packet, context, None).await?;
            if pickup.unit.tag == 2 && pickup.tile != u32::MAX {
                out.push(super::tracking::take_stored(pickup.unit.id, pickup.tile));
            }
            Ok(out)
        }
    }
}

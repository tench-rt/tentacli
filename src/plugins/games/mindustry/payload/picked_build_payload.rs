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
        Incoming::unpack(packet)?;
        decode::describe(packet, context, None).await
    }
}

use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;
use crate::plugins::games::mindustry::unit::Reference;

// UnitEnteredPayloadCallPacket moves the unit out of the sync list. A payload is not a destruction event.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Unit leaving the active world to become cargo.
    unit: Reference,
    // Destination building that accepts the unit, addressed by packed position.
    tile: u32,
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
        // InputHandler.unitEnteredPayload clears NetClient's removed flag so
        // the unit can be synchronized again when unloaded.
        decode::remove(packet, context, "unit_id", "Unit", "picked_up").await
    }
}

use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;
use crate::plugins::games::mindustry::unit::Reference;

// CommandUnitsCallPacket can target a building, a tagged unit or a point. Preserve all three slots.
// The server prepends the issuing player's ID to commands sent to other clients.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Sync ID of the player issuing this action. The relay supplies it separately from the
    // unit the player controls.
    player_id: i32,
    // Selected unit sync IDs. The count is in IDs, each occupying four bytes.
    count: u16,
    #[br(count = count)]
    unit_ids: Vec<u32>,
    // Optional building target. TypeIO.writeBuilding uses all bits set for null.
    tile: u32,
    // Alternative unit target. Tag 0 leaves this slot unused.
    target: Reference,
    // Optional destination in world units. TypeIO.writeVecNullable writes two NaNs for no
    // point.
    x: f32,
    y: f32,
    // One appends the order. Zero replaces the current order.
    queue: u8,
    // InputHandler.commandUnits waits for the last batch before calculating a formation for
    // all selected units.
    final_batch: u8,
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

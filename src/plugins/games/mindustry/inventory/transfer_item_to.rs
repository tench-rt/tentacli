use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;
use crate::plugins::games::mindustry::unit::Reference;

// TransferItemToCallPacket supplies both the source unit and the destination tile.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Optional source. TypeIO tag 0 means no unit stack to debit.
    unit: Reference,
    // Item content ID for the current map. TypeIO.writeItem reserves -1 for null.
    item: i16,
    // Number of items passed to the destination building.
    amount: i32,
    // Transfer origin in world units, supplied even when the source unit is absent.
    x: f32,
    y: f32,
    // Destination inventory at a packed tile position.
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
        decode::describe(packet, context, None).await
    }
}

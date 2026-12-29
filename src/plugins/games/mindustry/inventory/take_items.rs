use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;
use crate::plugins::games::mindustry::unit::Reference;

// TakeItemsCallPacket places the receiving TypeIO unit after the item and amount.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Source building, addressed by its packed tile.
    tile: u32,
    // Item content ID for the current map. TypeIO.writeItem reserves -1 for null.
    item: i16,
    // Upper bound on the transfer. Available stock and unit capacity can limit it.
    amount: i32,
    // Recipient of the stack, encoded by TypeIO.writeUnit.
    unit: Reference,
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

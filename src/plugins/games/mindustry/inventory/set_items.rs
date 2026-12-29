use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;

// TypeIO.writeItems pairs a signed content ID with a 32-bit stack size.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Stack {
    // Item content ID for the current map. TypeIO.writeItem reserves -1 for null.
    item: i16,
    // Replacement count for this item only.
    amount: i32,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Building whose item module receives the following stack updates.
    tile: u32,
    // Number of (item ID, count) records. Other item types retain their previous counts.
    count: u16,
    #[br(count = count)]
    items: Vec<Stack>,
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
        super::stacks::apply(packet, context).await
    }
}

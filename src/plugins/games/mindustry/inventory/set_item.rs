use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;

// SetItemCallPacket replaces one stack. Applying the same amount twice must leave the count unchanged.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Building whose inventory changes, addressed by packed tile.
    tile: u32,
    // Item content ID for the current map. TypeIO.writeItem reserves -1 for null.
    item: i16,
    // Absolute new count for this item. Zero empties this stack.
    amount: i32,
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

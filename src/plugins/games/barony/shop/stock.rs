use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Catalogue index from ItemType in items.hpp.
    item_type: u32,
    // Condition from 0 (broken) to 4 (excellent).
    status: i8,
    // Blessing level. Negative values mean cursed, zero neutral, positive blessed.
    beatitude: i8,
    // Number of items in this stack.
    count: u8,
    // Stable variant value used to choose the graphic and distinguish similar items.
    appearance: u32,
    // Bit 0 marks an identified item, bit 1 a buyback, bit 2 an extra consumable.
    // Bits 4..7 give the required trading level.
    shop_flags: u8,
    // Signed column and row within the merchant inventory.
    inventory_x: i8,
    inventory_y: i8,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        frame::unpack(packet, Incoming::unpack)?;
        Ok(vec![])
    }
}

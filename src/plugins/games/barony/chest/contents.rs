use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

// The host's CITM ends with stack and grid placement. Client RCIT starts
// with a slot, shifting the item fields despite the equal packet lengths.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Catalogue index from ItemType in items.hpp.
    item_type: u32,
    // Condition from 0 (broken) to 4 (excellent).
    status: u32,
    // Blessing level. Negative values mean cursed, zero neutral, positive blessed.
    beatitude: i32,
    // Number of items in this stack.
    count: u32,
    // Stable variant value used to choose the graphic and distinguish similar items.
    appearance: u32,
    // Whether the player knows the actual properties of this stack.
    identified: u8,
    // Nonzero forces a separate stack even if a matching item is already present.
    new_stack: u8,
    // Column and row in the chest grid.
    x: u8,
    y: u8,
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

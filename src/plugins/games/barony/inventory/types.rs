use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Receive {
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
    // World entity recorded as the owner. For a returning boomerang the client compares this
    // to the player entity (net.cpp, ITEM).
    owner_uid: u32,
    // Whether the player has identified the item.
    identified: u8,
}

// Inventory requests are decoded from recordings only. No gameplay type
// in this module implements BinWrite.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct ItemRequest {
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
    // Whether the player has identified the item.
    identified: u8,
    // Slot issuing the request. Host delivery uses owner_uid instead of this slot.
    player: u8,
}

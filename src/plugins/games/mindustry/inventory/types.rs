use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Clear {
    // Position of the building whose storage module is being emptied.
    tile: u32,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct TransferEffect {
    // Item content index used to choose the transfer visual.
    item: i16,
    // Start point of the animation in world units.
    x: f32,
    y: f32,
    // Receiving Itemsc sync ID. This is a raw entity reference without a unit tag.
    entity_id: i32,
}

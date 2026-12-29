use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct BuildingControl {
    // Player associated with the selection. The referenced tile may contain a controllable
    // building.
    player_id: i32,
    // Packed tile position. Point2.pack stores X in the high 16 bits and Y in the low 16.
    tile: u32,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Position {
    // World coordinates in simulation units. One tile spans eight units in v160.9.
    x: f32,
    y: f32,
}

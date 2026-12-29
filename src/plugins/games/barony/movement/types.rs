use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;
use crate::plugins::games::barony::fields::Fixed;

// The server corrects only X and Y in 1/32 world units. The same client tags
// also carry velocity, facing and a level identifier.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Correction {
    x: Fixed<i16, 32>,
    y: Fixed<i16, 32>,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Stance {
    player: u8,
    // Zero releases the stance. A nonzero value enables the stance selected by the tag.
    active: u8,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Spawn {
    player: u8,
    level: u8,
    // Spawn cell in the map grid. Multiply by 16 and add 8 for its world-space center.
    tile_x: u16,
    tile_y: u16,
    // Selects the secret branch with the same numeric dungeon level.
    secret_level: u8,
}

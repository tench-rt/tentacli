use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;

// These three messages address the obstacle layer in tiles, not world units.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Wall {
    // Column and row in the map grid. One tile spans 16 world units per axis.
    tile_x: u16,
    tile_y: u16,
}

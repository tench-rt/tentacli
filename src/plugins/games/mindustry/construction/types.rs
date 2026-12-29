use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct BuildingSpawn {
    // Packed position of the structure receiving a completion event. The opcode selects its
    // building subclass.
    tile: u32,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct TetherSpawn {
    // Home building of the new unit, packed as X in the high half and Y in the low half.
    tile: u32,
    // Sync ID of the new drone or tethered unit. Its full state arrives separately.
    unit_id: i32,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct FillTiles {
    // First corner in tile coordinates. The second corner is inclusive on both axes
    // (Tile.java).
    pub x: i32,
    pub y: i32,
    pub x2: i32,
    pub y2: i32,
    // Type of terrain to apply to every selected tile. The opcode selects floor or overlay.
    pub block: u16,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Terrain {
    // Type of terrain to apply to every selected tile. The opcode selects floor or overlay.
    pub block: u16,
    // Tile count for the sparse form. The rectangular form ends at the block ID.
    count: u16,
    // One Point2.pack word per tile, X in the high half and Y in the low half.
    #[br(count = count)]
    pub positions: Vec<u32>,
}

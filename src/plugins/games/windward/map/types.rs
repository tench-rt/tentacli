use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;
use crate::plugins::games::windward::fields::Compact;

// ZoneData.Serialize writes eight faction and distance slots, even
// when channel info advertises fewer factions. Map X/Y are grid indices.
// ZoneData.challengeLevel reads distance[0], with 255 standing for level 13.
#[derive(BinRead, Serialize, FieldsMetadata)]
pub(super) struct Cell {
    pub id: Compact,
    pub grid_x: Compact,
    pub grid_y: Compact,
    factions: [u8; 8],
    pub distance: [u8; 8],
    blocked: u8,
    contested_seconds: f32,
}

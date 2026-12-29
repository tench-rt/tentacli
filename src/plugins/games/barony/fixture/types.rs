use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;

// Open notifications contain only the fixture UID. A close notification
// and a key check also identify the interacting player by slot.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Interaction {
    // Slot of the player using the fixture.
    player: u8,
    // Level entity for the open interface or lock check.
    uid: u32,
}

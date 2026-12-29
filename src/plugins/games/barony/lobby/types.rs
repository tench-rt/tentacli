use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;

// Pause, disconnect and keep-alive all identify the player by lobby slot.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(in crate::plugins::games::barony) struct Slot {
    // Lobby index, with 0 reserved for the host. This slot is independent of the character
    // entity UID.
    pub(super) player: u8,
}

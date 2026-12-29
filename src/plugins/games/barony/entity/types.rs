use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub struct Reference {
    // Level-local entity ID shared by updates, interactions and removal.
    uid: u32,
}

// Selection and existence checks refer to the same player and entity fields.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Selection {
    // Lobby slot of the requester.
    player: u8,
    // World object the player selected or asked the host to check.
    uid: u32,
}

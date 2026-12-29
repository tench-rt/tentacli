use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct LoginResponse {
    // One-byte code whose meaning comes from the packet tag. Login refusal and character
    // selection have separate reason tables.
    pub(super) reason: u8,
}

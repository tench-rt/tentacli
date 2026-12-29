use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Object {
    // World reference used by single-object messages. The opcode determines whether this
    // identifies an item, a mobile or an attack target.
    serial: u32,
}

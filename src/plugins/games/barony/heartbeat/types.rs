use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;

// PNGU and PNGR carry the sender slot and the same probe sequence.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Probe {
    // Slot associated with the ping.
    pub(super) player: u8,
    // Correlation ID for PNGU and PNGR, independent of reliable delivery.
    pub(super) sequence: u32,
}

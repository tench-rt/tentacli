use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;
use crate::plugins::games::mindustry::unit::Reference;

// Units.unitDeath and unitDestroy take a raw sync ID.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct UnitDeath {
    // Groups.unit lookup key. Death and destruction refer to the original entity even after
    // it has left the sync group.
    object_id: u32,
}

// Other removal RPCs use TypeIO.writeUnit, including its type byte.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct UnitRemoved {
    // Tag 0 means no unit, 1 a controlled block by packed position and 2 a unit by sync ID.
    unit: Reference,
}

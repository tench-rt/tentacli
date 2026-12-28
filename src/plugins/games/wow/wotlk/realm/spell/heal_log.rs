use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;
use crate::plugins::games::wow::wotlk::realm::object::types::packed_guid::PackedGuid;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
pub struct Incoming {
    target_guid: PackedGuid,
    caster_guid: PackedGuid,
    spell_id: u32,
    damage: u32,
    overheal: u32,
    absorb: u32,
    #[br(map = |v: u8| v != 0)]
    critical: bool,
    unknown: u8,
}

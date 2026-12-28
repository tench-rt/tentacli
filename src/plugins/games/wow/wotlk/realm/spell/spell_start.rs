use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;
use crate::plugins::games::wow::wotlk::realm::object::types::packed_guid::PackedGuid;
use crate::plugins::games::wow::wotlk::realm::spell::types::{
    AmmoInfo, CastFlags, SpellImmunity, SpellTargets,
};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
pub struct Incoming {
    // CMaNGOS writes the item GUID for an item cast, otherwise the true caster.
    cast_item_guid: PackedGuid,
    caster_guid: PackedGuid,
    cast_count: u8,
    spell_id: u32,
    cast_flags: CastFlags,
    // Remaining cast time in milliseconds. SPELL_GO sends a map timestamp here.
    timestamp: u32,
    targets: SpellTargets,

    #[br(if(cast_flags.contains(CastFlags::AMMO)))]
    #[serde(skip_serializing_if = "Option::is_none")]
    ammo: Option<AmmoInfo>,

    #[br(if(cast_flags.contains(CastFlags::IMMUNITY)))]
    #[serde(skip_serializing_if = "Option::is_none")]
    immunity: Option<SpellImmunity>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn push_u32(bytes: &mut Vec<u8>, value: u32) {
        bytes.extend_from_slice(&value.to_le_bytes());
    }

    #[test]
    fn ammo_does_not_consume_following_immunity_fields() {
        let flags = CastFlags::AMMO | CastFlags::IMMUNITY;
        let mut bytes = Vec::new();
        bytes.push(0); // packed cast item guid
        bytes.push(0); // packed caster guid
        bytes.push(0); // cast count
        push_u32(&mut bytes, 1234); // spell id
        push_u32(&mut bytes, flags.bits());
        push_u32(&mut bytes, 2500); // cast timer
        push_u32(&mut bytes, 0); // TARGET_FLAG_SELF
        push_u32(&mut bytes, 5996); // ammo display id
        push_u32(&mut bytes, 24); // ammo inventory type
        push_u32(&mut bytes, 0x11); // school immunity
        push_u32(&mut bytes, 0x22); // mechanic immunity

        let mut cursor = Cursor::new(bytes.as_slice());
        let incoming = Incoming::read_le(&mut cursor).unwrap();

        let ammo = incoming.ammo.unwrap();
        let immunity = incoming.immunity.unwrap();
        assert_eq!(ammo.display_id, 5996);
        assert_eq!(ammo.inventory_type, 24);
        assert_eq!(immunity.school_immunity_mask, 0x11);
        assert_eq!(immunity.mechanic_immunity_mask, 0x22);
        assert_eq!(cursor.position() as usize, bytes.len());
    }
}

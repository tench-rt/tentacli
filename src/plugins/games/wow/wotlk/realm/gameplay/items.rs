use binrw::{BinRead, BinResult, Endian};
use serde::Serialize;
use std::io::{Read, Seek, SeekFrom};

use super::super::object::PackedGuid;
use crate::client::prelude::*;

// Player::SendNewItem uses 32-bit flags in build 12340. An existing stack
// has slot 0xFFFFFFFF. The item entry is a template ID, never a GUID.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
pub(super) struct ItemPush {
    player_guid: u64,
    received: u32,
    created: u32,
    show_in_chat: u32,
    bag: u8,
    slot: u32,
    item_entry: u32,
    suffix_factor: u32,
    random_property_id: i32,
    count: u32,
    inventory_count: u32,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
pub(super) struct Enchantment {
    // Build 12340 sends the item owner first. The caster can be empty
    // when the server reports an old enchantment being removed.
    target_guid: PackedGuid,
    caster_guid: PackedGuid,
    item_entry: u32,
    enchantment_id: u32,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
pub(super) struct Execute {
    caster_guid: PackedGuid,
    spell_id: u32,
    #[br(assert(effect_count <= MAX_TARGETS))]
    effect_count: u32,
    #[br(parse_with = effects, args(effect_count))]
    effects: Vec<Effect>,
}

// CMaNGOS SpellLog counts AddLog calls, which can include several records
// in one group. Stop at the packet boundary even if the count is larger.
fn effects<R: Read + Seek>(
    reader: &mut R,
    endian: Endian,
    (count,): (u32,),
) -> BinResult<Vec<Effect>> {
    let start = reader.stream_position()?;
    let end = reader.seek(SeekFrom::End(0))?;
    reader.seek(SeekFrom::Start(start))?;
    let mut groups = Vec::new();
    for _ in 0..count {
        if reader.stream_position()? == end {
            break;
        }
        let effect = Effect::read_options(reader, endian, ())?;
        // Unknown layouts have no byte length. Keep their header and leave
        // the rest in HEX instead of guessing where another effect starts.
        let unknown = effect.targets.is_empty();
        groups.push(effect);
        if unknown {
            break;
        }
    }
    Ok(groups)
}

// Local limits on per-packet groups and targets prevent large allocations
// from untrusted u32 counts. WotLK has three effect slots per spell.
const MAX_TARGETS: u32 = 256;

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Effect {
    effect_id: u32,
    #[br(assert(target_count <= MAX_TARGETS))]
    target_count: u32,
    #[br(if(matches!(effect_id, 8 | 19 | 24 | 28 | 33 | 50 | 56 | 59 | 62 | 68 | 76 | 83 | 101 | 102 | 104..=107 | 113 | 157)),
        count = target_count, args { inner: (effect_id,) })]
    targets: Vec<Target>,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(import(effect: u32))]
struct Target {
    // Create Item, Create Random Item, Feed Pet and Create Item 2 use entries.
    #[br(if(matches!(effect, 24 | 59 | 101 | 157)))]
    #[serde(skip_serializing_if = "Option::is_none")]
    item_entry: Option<u32>,
    #[br(if(item_entry.is_none()))]
    #[serde(skip_serializing_if = "Option::is_none")]
    target_guid: Option<PackedGuid>,
    #[br(if(matches!(effect, 8 | 19 | 62)))]
    #[serde(skip_serializing_if = "Option::is_none")]
    amount: Option<u32>,
    #[br(if(matches!(effect, 8 | 62)))]
    #[serde(skip_serializing_if = "Option::is_none")]
    power_type: Option<u32>,
    #[br(if(power_type.is_some()))]
    #[serde(skip_serializing_if = "Option::is_none")]
    multiplier: Option<f32>,
    #[br(if(effect == 68))]
    #[serde(skip_serializing_if = "Option::is_none")]
    interrupted_spell_id: Option<u32>,
}

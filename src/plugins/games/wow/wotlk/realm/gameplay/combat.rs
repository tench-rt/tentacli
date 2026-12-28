use binrw::BinRead;
use serde::Serialize;

use super::super::object::PackedGuid;
use super::super::spell::SpellMissInfo;
use crate::client::prelude::*;
use crate::enum_field;

// Build 12340 sends full GUIDs at attack start, packed GUIDs at stop and on hits.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
pub(super) struct AttackStart {
    attacker_guid: u64,
    target_guid: u64,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
pub(super) struct AttackStop {
    attacker_guid: PackedGuid,
    target_guid: PackedGuid,
    attacker_dead: u32,
}

// Each flagged section contains one value per damage school, after all lines.
const ABSORB: u32 = 0x20 | 0x40;
const RESIST: u32 = 0x80 | 0x100;
pub(super) const MISS: u32 = 0x10;
pub(super) const CRITICAL: u32 = 0x200;
const BLOCK: u32 = 0x2000;
const RAGE_GAIN: u32 = 0x0080_0000;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
pub(super) struct Swing {
    hit_info: u32,
    attacker_guid: PackedGuid,
    target_guid: PackedGuid,
    damage: u32,
    overkill: i32,
    line_count: u8,
    #[br(count = line_count)]
    lines: Vec<DamageLine>,
    #[br(if(hit_info & ABSORB != 0), count = line_count)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    absorbed: Vec<u32>,
    #[br(if(hit_info & RESIST != 0), count = line_count)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    resisted: Vec<i32>,
    target_state: TargetState,
    attacker_state: i32,
    spell_id: u32,
    #[br(if(hit_info & BLOCK != 0))]
    #[serde(skip_serializing_if = "Option::is_none")]
    blocked: Option<u32>,
    #[br(if(hit_info & RAGE_GAIN != 0))]
    #[serde(skip_serializing_if = "Option::is_none")]
    rage_gain: Option<u32>,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
struct DamageLine {
    school_mask: u32,
    raw_damage: f32,
    damage: u32,
}

enum_field! {
    enum TargetState: u8 {
        Unaffected = 0, Normal = 1, Dodge = 2, Parry = 3, Interrupt = 4,
        Block = 5, Evade = 6, Immune = 7, Deflect = 8,
    }
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
pub(super) struct SpellDamage {
    target_guid: PackedGuid,
    caster_guid: PackedGuid,
    spell_id: u32,
    damage: u32,
    overkill: i32,
    school_mask: u8,
    absorbed: u32,
    resisted: i32,
    periodic: u8,
    unused: u8,
    blocked: u32,
    hit_info: u32,
    // Optional combat debug rolls follow this byte.
    has_debug: u8,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
pub(super) struct SpellFailure {
    caster_guid: PackedGuid,
    cast_count: u8,
    spell_id: u32,
    reason: u8,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
pub(super) struct CastResult {
    cast_count: u8,
    spell_id: u32,
    // Additional arguments depend on the result code.
    result: u8,
}

// Local limits on the two u32 counts. CMaNGOS sends a single entry in each.
const MAX_LOG_ENTRIES: u32 = 256;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
pub(super) struct SpellMiss {
    spell_id: u32,
    caster_guid: u64,
    unknown: u8,
    #[br(assert(count <= MAX_LOG_ENTRIES))]
    count: u32,
    #[br(count = count)]
    misses: Vec<Miss>,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Miss {
    target_guid: u64,
    // Unlike SMSG_SPELL_GO, this log has no extra byte for a reflection.
    miss_condition: SpellMissInfo,
}

// Build 12340 uses an 8-bit power type for absolute values and a 32-bit
// power type in spell log entries.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
pub(super) struct PowerUpdate {
    guid: PackedGuid,
    power_type: u8,
    amount: u32,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
pub(super) struct Energize {
    target_guid: PackedGuid,
    caster_guid: PackedGuid,
    spell_id: u32,
    power_type: u32,
    amount: u32,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
pub(super) struct Periodic {
    target_guid: PackedGuid,
    caster_guid: PackedGuid,
    spell_id: u32,
    #[br(assert(count <= MAX_LOG_ENTRIES))]
    count: u32,
    #[br(count = count)]
    effects: Vec<Tick>,
}

// WotLK AuraType selects the layout of each tick. A mana or energy change
// shares the packet with health effects, but its amount is not HP.
pub(super) const DAMAGE: u32 = 3;
pub(super) const DAMAGE_PERCENT: u32 = 89;
pub(super) const HEAL: u32 = 8;
pub(super) const REGEN_HEALTH: u32 = 20;
const REGEN_MANA: u32 = 21;
const ENERGIZE: u32 = 24;
pub(super) const MANA_LEECH: u32 = 64;

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Tick {
    #[br(assert(matches!(aura_type, DAMAGE | DAMAGE_PERCENT | HEAL | REGEN_HEALTH | REGEN_MANA | ENERGIZE | MANA_LEECH)))]
    aura_type: u32,
    #[br(if(matches!(aura_type, REGEN_MANA | ENERGIZE | MANA_LEECH)))]
    #[serde(skip_serializing_if = "Option::is_none")]
    power_type: Option<u32>,
    amount: u32,
    #[br(if(power_type.is_none()))]
    #[serde(skip_serializing_if = "Option::is_none")]
    excess: Option<i32>,
    #[br(if(matches!(aura_type, DAMAGE | DAMAGE_PERCENT)))]
    #[serde(skip_serializing_if = "Option::is_none")]
    school_mask: Option<u32>,
    #[br(if(power_type.is_none()))]
    #[serde(skip_serializing_if = "Option::is_none")]
    absorbed: Option<u32>,
    #[br(if(school_mask.is_some()))]
    #[serde(skip_serializing_if = "Option::is_none")]
    resisted: Option<i32>,
    #[br(if(power_type.is_none()))]
    #[serde(skip_serializing_if = "Option::is_none")]
    critical: Option<u8>,
    #[br(if(aura_type == MANA_LEECH))]
    #[serde(skip_serializing_if = "Option::is_none")]
    multiplier: Option<f32>,
}

use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;
use crate::plugins::games::uo::fields::FixedString;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct MobileUpdate {
    serial: u32,
    body: u16,
    body_offset: i8,
    hue: u16,
    flags: u8,
    x: u16,
    y: u16,
    reserved: u16,
    direction: u8,
    z: i8,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Mobile {
    serial: u32,
    body: u16,
    x: u16,
    y: u16,
    z: i8,
    direction: u8,
    hue: u16,
    flags: u8,
    notoriety: u8,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct MobileIncoming {
    mobile: Mobile,
    #[br(parse_with = binrw::helpers::until_exclusive(|item: &Equipment| item.serial == 0))]
    equipment: Vec<Equipment>,
    // until_exclusive already consumed the zero serial. Keep its own HEX range.
    #[br(calc = 0)]
    terminator: u32,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Equipment {
    serial: u32,
    #[br(if(serial != 0))]
    graphic: u16,
    #[br(if(serial != 0))]
    layer: u8,
    #[br(if(serial != 0))]
    hue: u16,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Status {
    serial: u32,
    name: FixedString<30>,
    hits: u16,
    max_hits: u16,
    can_rename: u8,
    status_type: u8,
    #[br(if(status_type > 0))]
    stats: Option<Stats>,
    #[br(if(status_type >= 5))]
    max_weight: Option<u16>,
    #[br(if(status_type >= 5))]
    race: Option<u8>,
    #[br(if(status_type >= 3))]
    stat_cap: Option<u16>,
    #[br(if(status_type >= 3))]
    followers: Option<u8>,
    #[br(if(status_type >= 3))]
    max_followers: Option<u8>,
    #[br(if(status_type >= 4))]
    combat: Option<CombatStats>,
    #[br(if(status_type >= 6), try)]
    #[serde(skip_serializing_if = "Option::is_none")]
    modifiers: Option<Modifiers>,
    // Shards may append their own words or send a partial status block.
    #[br(parse_with = binrw::helpers::until_eof)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    extra_modifiers: Vec<i16>,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Stats {
    female: u8,
    strength: u16,
    dexterity: u16,
    intelligence: u16,
    stamina: u16,
    max_stamina: u16,
    mana: u16,
    max_mana: u16,
    gold: u32,
    armor: i16,
    weight: u16,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct CombatStats {
    fire_resistance: i16,
    cold_resistance: i16,
    poison_resistance: i16,
    energy_resistance: i16,
    luck: i16,
    min_damage: u16,
    max_damage: u16,
    tithing_points: u32,
}

// ServUO MobileStatus writes AOS.GetStatus indices 0..=14 for Classic
// clients, followed by 15..=28 for Enhanced clients.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Modifiers {
    max_physical_resistance: i16,
    max_fire_resistance: i16,
    max_cold_resistance: i16,
    max_poison_resistance: i16,
    max_energy_resistance: i16,
    defense_chance_increase: i16,
    max_defense_chance_increase: i16,
    hit_chance_increase: i16,
    swing_speed_increase: i16,
    damage_increase: i16,
    lower_reagent_cost: i16,
    spell_damage_increase: i16,
    faster_cast_recovery: i16,
    faster_casting: i16,
    lower_mana_cost: i16,
    #[br(try)]
    #[serde(skip_serializing_if = "Option::is_none")]
    enhanced: Option<EnhancedModifiers>,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct EnhancedModifiers {
    hits_regen: i16,
    stamina_regen: i16,
    mana_regen: i16,
    reflect_physical_damage: i16,
    enhance_potions: i16,
    bonus_strength: i16,
    bonus_dexterity: i16,
    bonus_intelligence: i16,
    hits_penalty: i16,
    stamina_penalty: i16,
    mana_penalty: i16,
    bonus_hits: i16,
    bonus_stamina: i16,
    bonus_mana: i16,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Attribute {
    serial: u32,
    maximum: u16,
    current: u16,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Attributes {
    serial: u32,
    max_hits: u16,
    hits: u16,
    max_mana: u16,
    mana: u16,
    max_stamina: u16,
    stamina: u16,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Damage {
    serial: u32,
    amount: u16,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct MobileAnimation {
    serial: u32,
    kind: u16,
    action: u16,
    animation_mode: u8,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct HealthBar {
    serial: u32,
    count: u16,
    #[br(count = count)]
    bars: Vec<Bar>,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Bar {
    kind: u16,
    value: u8,
}

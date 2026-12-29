use binrw::BinRead;
use serde::Serialize;

use super::super::object::PackedGuid;
use crate::client::prelude::*;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
pub(super) struct ChannelStart {
    caster_guid: PackedGuid,
    spell_id: u32,
    duration_ms: u32,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
pub(super) struct ZoneUnderAttack {
    zone_id: u32,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
pub(super) struct NewWorld {
    map_id: u32,
    // Transport passengers receive deck coordinates instead of world space.
    x: f32,
    y: f32,
    z: f32,
    direction: f32,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
pub(super) struct SummonRequest {
    summoner_guid: u64,
    zone_id: u32,
    timeout_ms: u32,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
pub(super) struct Achievement {
    player_guid: PackedGuid,
    achievement_id: u32,
    // WotLK sends packed calendar fields, not Unix time.
    earned_date: u32,
    reserved: u32,
}

// Local bound for the two u32 counts. CMaNGOS normally sends at most 32 each.
const MAX_MENU_ROWS: u32 = 256;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
pub(super) struct Gossip {
    // A gossip source can also be a game object.
    source_guid: u64,
    menu_id: u32,
    text_id: u32,
    #[br(assert(option_count <= MAX_MENU_ROWS))]
    option_count: u32,
    #[br(count = option_count)]
    options: Vec<GossipOption>,
    #[br(assert(quest_count <= MAX_MENU_ROWS))]
    quest_count: u32,
    #[br(count = quest_count)]
    quests: Vec<Quest>,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
struct GossipOption {
    index: u32,
    icon: u8,
    coded: u8,
    cost_copper: u32,
    text: NullTerminated<String>,
    prompt: NullTerminated<String>,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
pub(super) struct QuestList {
    source_guid: u64,
    title: NullTerminated<String>,
    emote_delay_ms: u32,
    emote_id: u32,
    // The standalone quest list uses u8, the list inside a gossip menu uses u32.
    quest_count: u8,
    #[br(count = quest_count)]
    quests: Vec<Quest>,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Quest {
    quest_id: u32,
    icon: u32,
    level: i32,
    flags: u32,
    repeatable: u8,
    title: NullTerminated<String>,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
pub(super) struct Inventory {
    vendor_guid: u64,
    item_count: u8,
    #[br(if(item_count == 0))]
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<u8>,
    #[br(count = item_count)]
    items: Vec<VendorItem>,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
struct VendorItem {
    slot: u32,
    item_id: u32,
    display_id: u32,
    // 0xFFFFFFFF indicates unlimited stock.
    available: u32,
    price_copper: u32,
    durability: u32,
    buy_count: u32,
    extended_cost: u32,
}

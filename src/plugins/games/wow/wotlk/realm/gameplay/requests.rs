//! Decode existing client messages for inspection only.
use binrw::BinRead;
use serde::Serialize;

use super::super::chat::{Emote, TextEmote};
use super::super::object::{PackedGuid, types::movement::Point3D};
use super::super::spell::types::TargetFlags;
use super::Decode;
use crate::client::prelude::*;
use crate::plugins::games::wow::wotlk::opcodes::Opcode;

pub(super) fn decoder(opcode: u32) -> Option<Decode> {
    Some(Decode(match opcode {
        Opcode::CMSG_ATTACKSWING
        | Opcode::CMSG_GOSSIP_HELLO
        | Opcode::CMSG_QUESTGIVER_HELLO
        | Opcode::CMSG_LIST_INVENTORY => |p| Target::unpack(p).map(drop),
        Opcode::CMSG_GOSSIP_SELECT_OPTION => |p| Select::unpack(p).map(drop),
        Opcode::CMSG_USE_ITEM => |p| UseItem::unpack(p).map(drop),
        Opcode::CMSG_CAST_SPELL => |p| Cast::unpack(p).map(drop),
        Opcode::CMSG_SUMMON_RESPONSE => |p| SummonResponse::unpack(p).map(drop),
        Opcode::CMSG_MESSAGECHAT => |p| Chat::unpack(p).map(drop),
        Opcode::CMSG_EMOTE => |p| Animation::unpack(p).map(drop),
        Opcode::CMSG_TEXT_EMOTE => |p| Gesture::unpack(p).map(drop),
        _ => return None,
    }))
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct SummonResponse {
    summoner_guid: u64,
    #[br(map = |v: u8| v != 0)]
    accepted: bool,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Chat {
    // WotLK client requests use u32 for the type. The reply uses u8.
    message_type: u32,
    language: u32,
    #[br(if(matches!(message_type, 7 | 17)))]
    #[serde(skip_serializing_if = "Option::is_none")]
    recipient_or_channel: Option<NullTerminated<String>>,
    // Addon payloads may contain arbitrary non-UTF-8 data.
    #[br(if(language != u32::MAX))]
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<NullTerminated<String>>,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Animation {
    emote_id: Emote,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Gesture {
    text_emote: TextEmote,
    emote_number: u32,
    target_guid: u64,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Target {
    target_guid: u64,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Select {
    target_guid: u64,
    menu_id: u32,
    // Coded options can have an extra input string. Leave it out of the event.
    option_index: u32,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct UseItem {
    bag: u8,
    slot: u8,
    cast_count: u8,
    spell_id: u32,
    item_guid: u64,
    glyph_index: u32,
    cast_flags: u8,
    targets: Targets,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Cast {
    cast_count: u8,
    spell_id: u32,
    cast_flags: u8,
    targets: Targets,
}

// CMaNGOS SpellCastTargets::read consumes client targets independently.
// The server's SpellTargets layout instead selects one primary object.
#[derive(BinRead, Serialize, FieldsMetadata)]
struct Targets {
    target_mask: TargetFlags,
    #[br(if(target_mask.intersects(TargetFlags::UNIT | TargetFlags::UNIT_MINIPET | TargetFlags::UNIT_ENEMY)))]
    #[serde(skip_serializing_if = "Option::is_none")]
    unit_target: Option<PackedGuid>,
    #[br(if(target_mask.intersects(TargetFlags::GAMEOBJECT | TargetFlags::LOCKED)))]
    #[serde(skip_serializing_if = "Option::is_none")]
    gameobject_target: Option<PackedGuid>,
    #[br(if(target_mask.contains(TargetFlags::ITEM)))]
    #[serde(skip_serializing_if = "Option::is_none")]
    item_target: Option<PackedGuid>,
    // The client packs a trade slot (e.g. 6) in place of the item GUID.
    // The server resolves it and sends the actual item GUID in SpellTargets.
    #[br(if(!target_mask.contains(TargetFlags::ITEM) && target_mask.contains(TargetFlags::TRADE_ITEM)))]
    #[serde(skip_serializing_if = "Option::is_none")]
    trade_slot: Option<PackedGuid>,
    #[br(if(target_mask.intersects(TargetFlags::CORPSE_ALLY | TargetFlags::CORPSE_ENEMY)))]
    #[serde(skip_serializing_if = "Option::is_none")]
    corpse_target: Option<PackedGuid>,
    #[br(if(target_mask.contains(TargetFlags::SOURCE_LOCATION)))]
    #[serde(skip_serializing_if = "Option::is_none")]
    source_transport: Option<PackedGuid>,
    #[br(if(target_mask.contains(TargetFlags::SOURCE_LOCATION)))]
    #[serde(skip_serializing_if = "Option::is_none")]
    source_pos: Option<Point3D>,
    #[br(if(target_mask.contains(TargetFlags::DEST_LOCATION)))]
    #[serde(skip_serializing_if = "Option::is_none")]
    dest_transport: Option<PackedGuid>,
    #[br(if(target_mask.contains(TargetFlags::DEST_LOCATION)))]
    #[serde(skip_serializing_if = "Option::is_none")]
    dest_pos: Option<Point3D>,
    #[br(if(target_mask.contains(TargetFlags::STRING)))]
    #[serde(skip_serializing_if = "Option::is_none")]
    string_target: Option<NullTerminated<String>>,
}

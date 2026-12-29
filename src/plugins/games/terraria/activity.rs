use serde_json::Value;

use super::objects;
use super::opcodes::{Module, Opcode};
use crate::client::prelude::*;

pub(super) fn collect(packet: &Packet) -> PacketActivity {
    let mut result = PacketActivity::default();
    if packet.metadata.packet_type != PacketType::Incoming {
        return result;
    }
    let Some((kind, field)) = action(&packet.metadata.opcode) else {
        return result;
    };
    let data: Value = serde_json::from_str(&packet.content.json).unwrap_or_default();
    if data["change"] == "unchanged" || data["stale_generation"] == true {
        return result;
    }
    match packet.metadata.opcode {
        PacketOpcode::U8(Opcode::TILE_SECTION) => {
            result.traffic = Some("Sections");
            result.events.push(event(packet, &data, "", kind, field));
            for (list, kind, field) in [
                ("chests", "CHEST", "chest_slot"),
                ("signs", "SIGN", "text"),
                ("entities", "FURNITURE", "entity_type"),
            ] {
                batch(packet, &data, list, kind, field, &mut result);
            }
        }
        PacketOpcode::U8(Opcode::AREA_TILE_CHANGE) => {
            result.traffic = Some("Tiles");
            batch(packet, &data, "tiles", kind, field, &mut result);
        }
        PacketOpcode::U32(Module::NET_LIQUID) => {
            result.traffic = Some("Liquids");
            batch(packet, &data, "liquids", kind, field, &mut result);
        }
        _ => {
            if matches!(
                packet.metadata.opcode,
                PacketOpcode::U8(Opcode::SYNC_PLAYER | Opcode::TOWN_NPC_INFO | Opcode::CHEST_NAME)
            ) && let (Some(id), Some(name)) = (data["object_id"].as_u64(), data["name"].as_str())
            {
                // The initial NPC appearance already names its species.
                let label = data["given_name"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or(name);
                result.identified = Some((id, label.to_owned()));
            }
            result.traffic = match packet.metadata.opcode {
                PacketOpcode::U8(Opcode::SYNC_NPC) => Some("NPCs"),
                PacketOpcode::U8(Opcode::PLAYER_CONTROLS) => Some("MOVEMENT"),
                PacketOpcode::U8(Opcode::SYNC_PROJECTILE) => Some("Projectiles"),
                _ => None,
            };
            result.events.push(event(packet, &data, "", kind, field));
        }
    }
    result
}

fn batch(
    packet: &Packet,
    data: &Value,
    list: &str,
    kind: &'static str,
    field: &str,
    result: &mut PacketActivity,
) {
    if let Some(rows) = data[list].as_array() {
        for (index, row) in rows.iter().enumerate() {
            if row["change"] == "unchanged" {
                continue;
            }
            let mut action = event(packet, row, &format!("{list}/{index}/"), kind, field);
            // Section furniture belongs to the initial snapshot, not to
            // the list of edits performed by players during the session.
            action.object_only = matches!(
                packet.metadata.opcode,
                PacketOpcode::U8(Opcode::TILE_SECTION)
            );
            result.events.push(action);
        }
    }
}

fn path(packet: &Packet, prefix: &str, field: &str) -> String {
    let candidate = format!("{prefix}{field}");
    if packet.field_bits(&candidate).is_some() {
        return candidate;
    }
    // An optional value, e.g. an empty buff list, may not have a byte.
    // Stay inside this record even when the preceding one has that value.
    packet
        .metadata
        .offsets_info
        .iter()
        .filter(|(k, _)| k.starts_with(prefix) && packet.field_bits(k).is_some())
        .min_by_key(|(_, span)| span.offset)
        .map(|(k, _)| k.clone())
        .unwrap_or_default()
}

fn event(packet: &Packet, row: &Value, prefix: &str, kind: &'static str, field: &str) -> Activity {
    use PacketOpcode::{U8, U32};
    let id = row["object_id"].as_u64();
    let name = row["name"].as_str().unwrap_or_default();
    let transition = match row["change"].as_str() {
        Some("appeared") => ActivityTransition::Appeared,
        Some("left") => ActivityTransition::LeftView,
        Some("destroyed") => ActivityTransition::Destroyed,
        _ => ActivityTransition::Other,
    };
    let position = row["x"]
        .as_f64()
        .zip(row["y"].as_f64())
        .map(|(x, y)| format!("({x:.1}, {y:.1})"));
    let point = position.as_deref().unwrap_or_default();
    let op = &packet.metadata.opcode;
    let summary = match *op {
        U8(Opcode::WORLD_DATA) if row["change"] == "updated" => {
            let time = if row["time_flags"].as_u64().unwrap_or(0) & 1 == 1 {
                "Day"
            } else {
                "Night"
            };
            let hardmode = if row["hardmode"] == true {
                " · Hardmode"
            } else {
                ""
            };
            format!(
                "{} · {time}{hardmode}",
                row["world_name"].as_str().unwrap_or_default()
            )
        }
        U8(Opcode::WORLD_DATA) => format!(
            "{} · {} × {} tiles",
            row["world_name"].as_str().unwrap_or_default(),
            row["width"],
            row["height"]
        ),
        U8(Opcode::TILE_SECTION) if prefix.is_empty() => format!(
            "Section at ({}, {}) · {} chests, {} signs",
            row["tile_x"], row["tile_y"], row["chest_count"], row["sign_count"]
        ),
        U8(Opcode::TILE_SECTION) => "Loaded".into(),
        U8(Opcode::SYNC_PLAYER | Opcode::TOWN_NPC_INFO | Opcode::CHEST_NAME) => "Identified".into(),
        U8(Opcode::PLAYER_ACTIVE) if row["active"] == 0 => "Left the world".into(),
        U8(Opcode::PLAYER_ACTIVE) => "Joined the world".into(),
        U8(Opcode::PLAYER_SPAWN) => "Spawned".into(),
        U8(Opcode::TOGGLE_PVP) => if row["hostile"] == 0 {
            "PvP off"
        } else {
            "PvP on"
        }
        .into(),
        U8(Opcode::TEAM_CHANGE | Opcode::TEAM_CHANGE_FROM_UI) => format!("Team {}", row["team"]),
        U8(Opcode::SYNC_LOADOUT) => format!("Switched to loadout {}", row["loadout"]),
        U8(Opcode::SYNC_TALK_NPC) => match row["participants"][0]["name"].as_str() {
            Some(target) => format!("Talking to {target}"),
            None => "Ended conversation".into(),
        },
        U8(Opcode::NPC_HOME) if row["housing"] == 1 => "Homeless".into(),
        U8(Opcode::NPC_HOME) => format!("Home at ({}, {})", row["home_x"], row["home_y"]),
        U8(Opcode::SYNC_CHEST_SIZE) => format!("{} slots", row["capacity"]),
        U8(Opcode::SYNC_PLAYER_CHEST | Opcode::SYNC_PLAYER_CHEST_INDEX)
            if row["chest_index"] == -1 =>
        {
            "Closed chest".into()
        }
        U8(Opcode::SYNC_PLAYER_CHEST_INDEX) => format!(
            "Opened {}",
            row["participants"][0]["name"].as_str().unwrap_or("chest")
        ),
        U8(Opcode::SYNC_PLAYER_CHEST) => "Opened chest".into(),
        U8(Opcode::SHOP_OVERRIDE) => format!(
            "{} ×{} · {} copper",
            row["item_name"].as_str().unwrap_or("Stock"),
            row["stack"],
            row["price_copper"]
        ),
        U8(Opcode::ADD_NPC_BUFF | Opcode::ADD_PLAYER_BUFF_PVP) => format!(
            "{} · {} ticks",
            row["buff_name"].as_str().unwrap_or("Effect"),
            row["ticks"]
        ),
        U8(Opcode::REQUEST_NPC_BUFF_REMOVAL) => {
            format!("Remove {}", row["buff_name"].as_str().unwrap_or("effect"))
        }
        U8(Opcode::WORLD_ALIGNMENT) => format!(
            "Hallow {}% · Corruption {}% · Crimson {}%",
            row["hallow_percent"], row["corruption_percent"], row["crimson_percent"]
        ),
        U8(Opcode::INVASION_PROGRESS_REPORT) => format!(
            "Wave {} · {} / {}",
            row["wave"], row["progress"], row["maximum"]
        ),
        U8(Opcode::COMBAT_TEXT_INT) => format!("{} at {point}", row["amount"]),
        U8(Opcode::PLAYER_LIFE) => format!("HP {} / {}", row["life"], row["max_life"]),
        U8(Opcode::PLAYER_MANA) => format!("Mana {} / {}", row["mana"], row["max_mana"]),
        U8(Opcode::PLAYER_HEAL | Opcode::HEAL_PLAYER) => format!("Healed {} HP", row["amount"]),
        U8(Opcode::MANA_EFFECT) => format!("Gained {} mana", row["amount"]),
        U8(Opcode::PLAYER_CONTROLS | Opcode::ITEM_POSITION) => format!("Moved to {point}"),
        U8(Opcode::SYNC_NPC | Opcode::SYNC_PROJECTILE) => match transition {
            ActivityTransition::Appeared => format!("Appeared at {point}"),
            ActivityTransition::LeftView => "Left view".into(),
            _ if row["life"].is_number() => format!("{point} · {} HP", row["life"]),
            _ => format!("Moved to {point}"),
        },
        U8(Opcode::KILL_PROJECTILE) => format!("Ended {point}"),
        U8(Opcode::DAMAGE_NPC) if row["damage"].as_i64().is_some_and(|n| n < 0) => {
            "Defeated".into()
        }
        U8(Opcode::DAMAGE_NPC | Opcode::PLAYER_HURT_V2 | Opcode::NPC_DEBUFF_DAMAGE) => {
            format!("Took {} damage", row["damage"])
        }
        U8(Opcode::PLAYER_DEATH_V2) => format!("Died · {} damage", row["damage"]),
        U8(Opcode::SYNC_ITEM | Opcode::SPAWN_INSTANCED_ITEM) if row["change"] != "left" => {
            format!("×{} {point}", row["stack"])
        }
        U8(Opcode::SYNC_ITEM | Opcode::SPAWN_INSTANCED_ITEM | Opcode::SYNC_ITEM_DESPAWN) => {
            "Removed".into()
        }
        U8(Opcode::SYNC_CHEST_ITEM | Opcode::SYNC_EQUIPMENT) => match row["item_name"].as_str() {
            Some(item) => format!("Slot {} · {item} ×{}", row["slot"], row["stack"]),
            None => format!(
                "Cleared slot {} · {}",
                row["slot"],
                row["previous_item"].as_str().unwrap_or_default()
            ),
        },
        U8(Opcode::SMART_TEXT_MESSAGE | Opcode::COMBAT_TEXT_STRING) | U32(Module::NET_TEXT) => {
            row["text"].as_str().unwrap_or_default().into()
        }
        U8(Opcode::TILE_MANIPULATION | Opcode::CHEST_UPDATES) => format!(
            "{}{}",
            row["opcode_meaning"].as_str().unwrap_or("Tile change"),
            if row["failed"] == true {
                " (failed)"
            } else {
                ""
            }
        ),
        U8(Opcode::AREA_TILE_CHANGE) if row["change"] == "left" => "Cleared".into(),
        U8(Opcode::AREA_TILE_CHANGE) => "Tile update".into(),
        U8(Opcode::LIQUID_UPDATE) | U32(Module::NET_LIQUID) => format!(
            "{} {}/255",
            row["fluid"].as_str().unwrap_or("Liquid"),
            row["amount"]
        ),
        U8(Opcode::PLAYER_BUFFS | Opcode::NPC_BUFFS) => format!(
            "{} active effects",
            row["buffs"].as_array().map_or(0, Vec::len)
        ),
        U8(Opcode::TELEPORT_ENTITY)
            if row["flags"]
                .as_u64()
                .is_some_and(|flags| flags & 3 == 3 || flags & 4 != 0) =>
        {
            row["opcode_meaning"].as_str().unwrap_or("Teleport").into()
        }
        U8(
            Opcode::TELEPORT_ENTITY
            | Opcode::TELEPORT_PLAYER_THROUGH_PORTAL
            | Opcode::TELEPORT_NPC_THROUGH_PORTAL,
        ) => format!("Teleported to {point}"),
        U32(Module::NET_PING) => format!("Map ping {point}"),
        U32(Module::NET_BESTIARY) => format!(
            "{} · {}",
            row["species"].as_str().unwrap_or_default(),
            row["opcode_meaning"].as_str().unwrap_or_default()
        ),
        _ => row["opcode_meaning"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| packet.metadata.packet_name.replace('_', " ").to_lowercase()),
    };
    let mut event = Activity {
        kind,
        transition,
        // History prepends a late name to the original appearance. Keep the
        // initial movement useful without repeating its fallback coordinates.
        text: if matches!(op, U8(Opcode::PLAYER_CONTROLS))
            && matches!(transition, ActivityTransition::Appeared)
        {
            format!("{summary} · player slot {}", row["player_slot"])
        } else if name.is_empty() {
            summary
        } else {
            format!("{name} · {summary}")
        },
        path: path(packet, prefix, field),
        details: &[
            ("Name", "name"),
            ("Item", "item_name"),
            ("HP", "life"),
            ("Damage", "damage"),
            ("X", "x"),
            ("Y", "y"),
        ],
        ..Default::default()
    };
    if let Some(id) = id {
        event.participant(id, objects::kind(row));
        if matches!(event.transition, ActivityTransition::Appeared)
            && matches!(objects::kind(row), Some("Player" | "NPC" | "Chest"))
        {
            event.awaiting_name = Some(id);
        }
    }
    if let Some(others) = row["participants"].as_array() {
        for other in others {
            if let Some(id) = other["object_id"].as_u64() {
                event.participant(id, objects::kind(other));
            }
        }
    }
    if matches!(event.transition, ActivityTransition::Other) {
        let group = match *op {
            U8(Opcode::PLAYER_CONTROLS) => Some("MOVEMENT"),
            U8(Opcode::SYNC_NPC) => Some("NPC_UPDATES"),
            U8(Opcode::SYNC_PROJECTILE) => Some("PROJECTILE_UPDATES"),
            U8(Opcode::ITEM_POSITION) => Some("ITEM_MOVEMENT"),
            U8(Opcode::SYNC_EQUIPMENT) => Some("EQUIPMENT"),
            U8(Opcode::SYNC_CHEST_ITEM) => Some("CHEST_CONTENTS"),
            U8(Opcode::ITEM_ROTATION_AND_ANIMATION) => Some("ITEM_ANIMATION"),
            U8(Opcode::AREA_TILE_CHANGE) => Some("TILE_CHANGES"),
            U8(Opcode::LIQUID_UPDATE) | U32(Module::NET_LIQUID) => Some("LIQUID_UPDATES"),
            U8(Opcode::DAMAGE_NPC | Opcode::PLAYER_HURT_V2) => Some("HITS"),
            U8(Opcode::NPC_DEBUFF_DAMAGE) => Some("DAMAGE_OVER_TIME"),
            U8(Opcode::TILE_SECTION) if prefix.is_empty() => Some("WORLD_SECTIONS"),
            U32(Module::NET_CREATIVE_PERMISSIONS) => Some("JOURNEY_PERMISSIONS"),
            U32(Module::NET_CREATIVE_POWERS) => Some("JOURNEY_POWERS"),
            U32(Module::NET_LEASHED_ENTITY) => Some("LEASHED_ENTITY_UPDATES"),
            _ => None,
        };
        if let Some(action) = group {
            event.group_by(action, id.unwrap_or(0), name.to_owned(), position);
        }
    }
    event
}

// The right-hand field is the preferred source byte for this action.
// Keep handshake, time sync, acknowledgements, reserved and obsolete IDs out
// of Activity. NetPingModule is a map marker, distinct from MessageID.Ping.
pub(super) fn action(opcode: &PacketOpcode) -> Option<(&'static str, &'static str)> {
    use PacketOpcode::{U8, U32};
    Some(match *opcode {
        U8(Opcode::SYNC_PLAYER) => ("PLAYER", "name"),
        U8(Opcode::SYNC_EQUIPMENT) => ("EQUIPMENT", "item_type"),
        U8(Opcode::WORLD_DATA) => ("WORLD", "world_name"),
        U8(Opcode::TILE_SECTION) => ("SECTION", "tile_x"),
        U8(Opcode::TILE_FRAME_SECTION) => ("SECTION", "left"),
        U8(Opcode::PLAYER_SPAWN) => ("SPAWN", "reason"),
        U8(Opcode::PLAYER_CONTROLS) => ("MOVE", "x"),
        U8(Opcode::PLAYER_ACTIVE) => ("PLAYER", "active"),
        U8(Opcode::PLAYER_LIFE) => ("HEALTH", "life"),
        U8(Opcode::TILE_MANIPULATION) => ("TILE", "action"),
        U8(Opcode::TOGGLE_DOOR_STATE) => ("TILE", "action"),
        U8(Opcode::AREA_TILE_CHANGE) => ("TILE", "flags"),
        U8(Opcode::SYNC_ITEM) => ("ITEM", "item_type"),
        U8(Opcode::ITEM_OWNER) => ("ITEM", "owner_slot"),
        U8(Opcode::SYNC_NPC) => ("NPC", "x"),
        U8(Opcode::SYNC_PROJECTILE) => ("PROJECTILE", "x"),
        U8(Opcode::DAMAGE_NPC) => ("HIT", "damage"),
        U8(Opcode::KILL_PROJECTILE) => ("PROJECTILE", "key"),
        U8(Opcode::TOGGLE_PVP) => ("PVP", "hostile"),
        U8(Opcode::REQUEST_CHEST_OPEN) => ("CHEST", "tile_x"),
        U8(Opcode::SYNC_CHEST_ITEM) => ("CHEST", "item_type"),
        U8(Opcode::SYNC_PLAYER_CHEST) => ("CHEST", "chest_index"),
        U8(Opcode::CHEST_UPDATES) => ("CHEST", "action"),
        U8(Opcode::PLAYER_HEAL) => ("HEAL", "amount"),
        U8(Opcode::SYNC_PLAYER_ZONE) => ("PLAYER", "zones/0"),
        U8(Opcode::RELEASE_ITEM_OWNERSHIP) => ("ITEM", "item_slot"),
        U8(Opcode::SYNC_TALK_NPC) => ("NPC", "talk_npc"),
        U8(Opcode::ITEM_ROTATION_AND_ANIMATION) => ("USE", "rotation"),
        U8(Opcode::PLAYER_MANA) => ("MANA", "mana"),
        U8(Opcode::MANA_EFFECT) => ("MANA", "amount"),
        U8(Opcode::TEAM_CHANGE) => ("TEAM", "team"),
        U8(Opcode::OPEN_SIGN_REQUEST) => ("SIGN", "tile_x"),
        U8(Opcode::OPEN_SIGN_RESPONSE) => ("SIGN", "text"),
        U8(Opcode::LIQUID_UPDATE) => ("LIQUID", "amount"),
        U8(Opcode::PLAYER_BUFFS) => ("BUFF", "buffs/0/buff_type"),
        U8(Opcode::MISC_DATA_SYNC) => ("WORLD", "action"),
        U8(Opcode::LOCK_AND_UNLOCK) => ("TILE", "action"),
        U8(Opcode::ADD_NPC_BUFF) => ("BUFF", "buff_type"),
        U8(Opcode::NPC_BUFFS) => ("BUFF", "buffs/0/buff_type"),
        U8(Opcode::ADD_PLAYER_BUFF_PVP) => ("BUFF", "buff_type"),
        U8(Opcode::TOWN_NPC_INFO) => ("NPC", "given_name"),
        U8(Opcode::WORLD_ALIGNMENT) => ("WORLD", "corruption_percent"),
        U8(Opcode::INSTRUMENT_SOUND) => ("SOUND", "pitch"),
        U8(Opcode::HIT_SWITCH) => ("WIRE", "tile_x"),
        U8(Opcode::NPC_HOME) => ("NPC", "housing"),
        U8(Opcode::SPAWN_BOSS_USE_LICENSE_START_EVENT) => ("WORLD", "request"),
        U8(Opcode::SYNC_DODGE) => ("DODGE", "dodge"),
        U8(Opcode::SYNC_TILE_PAINT_OR_COATING) => ("TILE", "tile_paint"),
        U8(Opcode::SYNC_WALL_PAINT_OR_COATING) => ("TILE", "wall_paint"),
        U8(Opcode::TELEPORT_ENTITY) => ("TELEPORT", "x"),
        U8(Opcode::HEAL_PLAYER) => ("HEAL", "amount"),
        U8(Opcode::CHEST_NAME) => ("CHEST", "chest_name"),
        U8(Opcode::BUG_CATCHING) => ("NPC", "npc_slot"),
        U8(Opcode::BUG_RELEASING) => ("NPC", "npc_type"),
        U8(Opcode::TRAVEL_MERCHANT_ITEMS) => ("SHOP", "item_types/0"),
        U8(Opcode::REQUEST_TELEPORTATION_BY_SERVER) => ("TELEPORT", "source"),
        U8(Opcode::ANGLER_QUEST) => ("QUEST", "quest"),
        U8(Opcode::ANGLER_QUEST_FINISHED) => ("QUEST", ""),
        U8(Opcode::QUESTS_COUNT_SYNC) => ("PLAYER", "angler_quests"),
        U8(Opcode::TEMPORARY_ANIMATION) => ("TILE", "animation"),
        U8(Opcode::INVASION_PROGRESS_REPORT) => ("INVASION", "progress"),
        U8(Opcode::PLACE_OBJECT) => ("TILE", "tile_type"),
        U8(Opcode::SYNC_PLAYER_CHEST_INDEX) => ("CHEST", "chest_index"),
        U8(Opcode::COMBAT_TEXT_INT) => ("COMBAT", "amount"),
        U8(Opcode::PLAYER_STEALTH) => ("PLAYER", "stealth"),
        U8(Opcode::QUICK_STACK_CHESTS) => ("CHEST", "count"),
        U8(Opcode::TILE_ENTITY_SHARING) => ("FURNITURE", "entity_id"),
        U8(Opcode::TILE_ENTITY_PLACEMENT) => ("FURNITURE", "entity_type"),
        U8(Opcode::ITEM_TWEAKER) => ("ITEM", "flags"),
        U8(Opcode::ITEM_FRAME_TRY_PLACING) => ("FURNITURE", "item_type"),
        U8(Opcode::SPAWN_INSTANCED_ITEM) => ("ITEM", "item_type"),
        U8(Opcode::SYNC_EMOTE_BUBBLE) => ("EMOTE", "emoji"),
        U8(Opcode::SYNC_EXTRA_VALUE) => ("NPC", "extra_value"),
        U8(Opcode::MURDER_SOMEONE_ELSES_PORTAL) => ("PROJECTILE", "portal"),
        U8(Opcode::TELEPORT_PLAYER_THROUGH_PORTAL) => ("TELEPORT", "x"),
        U8(Opcode::ACHIEVEMENT_NPC_KILLED) => ("ACHIEVEMENT", "npc_type"),
        U8(Opcode::ACHIEVEMENT_MESSAGE_EVENT_HAPPENED) => ("ACHIEVEMENT", "progression"),
        U8(Opcode::MINION_REST_TARGET_UPDATE) => ("MINION", "rest_x"),
        U8(Opcode::TELEPORT_NPC_THROUGH_PORTAL) => ("TELEPORT", "x"),
        U8(Opcode::UPDATE_TOWER_SHIELD_STRENGTHS) => ("INVASION", "solar"),
        U8(Opcode::NEBULA_LEVELUP_REQUEST) => ("BUFF", "buff_type"),
        U8(Opcode::MOON_LORD_HORROR) => ("INVASION", "remaining_ticks"),
        U8(Opcode::SHOP_OVERRIDE) => ("SHOP", "item_type"),
        U8(Opcode::GEM_LOCK_TOGGLE) => ("WIRE", "on"),
        U8(Opcode::POOF_OF_SMOKE) => ("EFFECT", "x"),
        U8(Opcode::SMART_TEXT_MESSAGE) => ("CHAT", "message/text"),
        U8(Opcode::WIRED_CANNON_SHOT) => ("WIRE", "damage"),
        U8(Opcode::MASS_WIRE_OPERATION) => ("WIRE", "mode"),
        U8(Opcode::MASS_WIRE_OPERATION_PAY) => ("WIRE", "item_type"),
        U8(Opcode::TOGGLE_PARTY) => ("WORLD", ""),
        U8(Opcode::SPECIAL_FX) => ("EFFECT", "effect"),
        U8(Opcode::CRYSTAL_INVASION_START) => ("INVASION", "tile_x"),
        U8(Opcode::CRYSTAL_INVASION_WIPE) => ("INVASION", ""),
        U8(Opcode::MINION_ATTACK_TARGET_UPDATE) => ("MINION", "target_npc"),
        U8(Opcode::CRYSTAL_INVASION_SEND_WAIT_TIME) => ("INVASION", "remaining_ticks"),
        U8(Opcode::PLAYER_HURT_V2) => ("HIT", "damage"),
        U8(Opcode::PLAYER_DEATH_V2) => ("DEATH", "damage"),
        U8(Opcode::COMBAT_TEXT_STRING) => ("COMBAT", "message/text"),
        U8(Opcode::EMOJI) => ("EMOTE", "emoji"),
        U8(Opcode::DISPLAY_DOLL_ITEM) => ("FURNITURE", "command"),
        U8(Opcode::REQUEST_TILE_ENTITY_INTERACTION) => ("FURNITURE", "entity_id"),
        U8(Opcode::WEAPONS_RACK_TRY_PLACING) => ("FURNITURE", "item_type"),
        U8(Opcode::HAT_RACK_ITEM) => ("FURNITURE", "item_type"),
        U8(Opcode::SYNC_TILE_PICKING) => ("TILE", "pick_damage"),
        U8(Opcode::SYNC_REVENGE_MARKER) => ("COMBAT", "marker"),
        U8(Opcode::REMOVE_REVENGE_MARKER) => ("COMBAT", "marker"),
        U8(Opcode::LAND_GOLF_BALL_IN_CUP) => ("GOLF", "hits"),
        U8(Opcode::FISH_OUT_NPC) => ("NPC", "npc_type"),
        U8(Opcode::TAMPER_WITH_NPC) => ("NPC", "action"),
        U8(Opcode::PLAY_LEGACY_SOUND) => ("SOUND", "sound"),
        U8(Opcode::FOOD_PLATTER_TRY_PLACING) => ("FURNITURE", "item_type"),
        U8(Opcode::UPDATE_PLAYER_LUCK_FACTORS) => ("PLAYER", "torch_luck"),
        U8(Opcode::DEAD_PLAYER) => ("PLAYER", "player_slot"),
        U8(Opcode::SYNC_CAVERN_MONSTER_TYPE) => ("WORLD", "types/0/0"),
        U8(Opcode::REQUEST_NPC_BUFF_REMOVAL) => ("BUFF", "buff_type"),
        U8(Opcode::SET_MISC_EVENT_VALUES) => ("WORLD", "event"),
        U8(Opcode::REQUEST_LUCY_POPUP) => ("EFFECT", "source"),
        U8(Opcode::SYNC_PROJECTILE_TRACKERS) => ("PROJECTILE", "bank_key"),
        U8(Opcode::CRYSTAL_INVASION_REQUESTED_TO_SKIP_WAIT_TIME) => ("INVASION", ""),
        U8(Opcode::REQUEST_QUEST_EFFECT) => ("QUEST", ""),
        U8(Opcode::SHIMMER_ACTIONS) => ("ITEM", "action"),
        U8(Opcode::SYNC_LOADOUT) => ("EQUIPMENT", "loadout"),
        U8(Opcode::DEAD_CELLS_DISPLAY_JAR_TRY_PLACING) => ("FURNITURE", "item_type"),
        U8(Opcode::SPECTATE_PLAYER) => ("PLAYER", "spectating"),
        U8(Opcode::SYNC_ITEM_DESPAWN) => ("ITEM", "item_slot"),
        U8(Opcode::ITEM_USE_SOUND) => ("USE", "player_slot"),
        U8(Opcode::NPC_DEBUFF_DAMAGE) => ("HIT", "damage"),
        U8(Opcode::SYNC_CHEST_SIZE) => ("CHEST", "capacity"),
        U8(Opcode::LEASHED_ENTITY_ANCHOR_PLACE_ITEM) => ("FURNITURE", "item_type"),
        U8(Opcode::TEAM_CHANGE_FROM_UI) => ("TEAM", "team"),
        U8(Opcode::EXTRA_SPAWN_SECTION_LOADED) => ("SPAWN", "player_slot"),
        U8(Opcode::REQUEST_SECTION) => ("SECTION", "section_x"),
        U8(Opcode::ITEM_POSITION) => ("ITEM", "x"),
        U32(Module::NET_WALL_SCAN) => ("PLAYER", "inside_unbreakable_walls"),
        U32(Module::NET_PYLON) => ("TILE", "pylon_type"),
        U32(Module::NET_LEASHED_ENTITY) => ("NPC", "slot"),
        U32(Module::NET_LIQUID) => ("LIQUID", "amount"),
        U32(Module::NET_AMBIENCE) => ("EFFECT", "sky_type"),
        U32(Module::NET_PARTICLES) => ("EFFECT", "effect"),
        U32(Module::NET_TEXT) => ("CHAT", "message/text"),
        U32(Module::NET_PING) => ("MAP", "x"),
        U32(Module::NET_BESTIARY) => ("BESTIARY", "npc_type"),
        U32(Module::NET_BANNERS) => ("BESTIARY", "action"),
        U32(Module::NET_CREATIVE_UNLOCKS) => ("RESEARCH", "item_type"),
        U32(Module::NET_CREATIVE_REPORT) => ("RESEARCH", "item_type"),
        U32(Module::NET_CREATIVE_POWERS) => ("JOURNEY", "power"),
        U32(Module::NET_CREATIVE_PERMISSIONS) => ("JOURNEY", "power"),
        U32(Module::NET_CRAFTING) => ("CRAFT", "accepted"),
        _ => return None,
    })
}

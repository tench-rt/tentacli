//! Project the decoded packet at its original time. Never use a later map
//! to resolve a unit type, player name, building tile or team.

use serde_json::Value;

use super::objects;
use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) fn collect(packet: &Packet) -> PacketActivity {
    let PacketOpcode::U8(id) = packet.metadata.opcode else {
        return PacketActivity::default();
    };
    let mut result = PacketActivity::default();
    let data: Value = serde_json::from_str(&packet.content.json).unwrap_or_default();
    match id {
        Opcode::STREAM_BEGIN
        | Opcode::STREAM_CHUNK
        | Opcode::CONNECT_PACKET
        | Opcode::ASSET_REQUIREMENT_STREAM
        | Opcode::ASSET_STREAM
        | Opcode::TEXTURE_STREAM
        | Opcode::CONNECT
        | Opcode::CONNECT_CONFIRM
        | Opcode::PING
        | Opcode::PING_RESPONSE
        | Opcode::REQUEST_ASSETS
        | Opcode::REQUEST_DEBUG_STATUS
        | Opcode::REQUEST_WORLD
        | Opcode::REQUEST_BLOCK_SNAPSHOT
        | Opcode::DEBUG_STATUS_CLIENT
        | Opcode::DEBUG_STATUS_CLIENT_UNRELIABLE
        | Opcode::CLIENT_SNAPSHOT => return result,
        Opcode::CLIENT_PLAN_SNAPSHOT_RECEIVED | Opcode::CLIENT_PLAN_SNAPSHOT
            if data["plan_count"] == 0 =>
        {
            return result;
        }
        Opcode::WORLD_STREAM => {
            result.events.push(Activity {
                kind: "MAP",
                text: format!(
                    "Loaded {} · {}×{} · wave {}",
                    data["map"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .unwrap_or("map"),
                    data["width"],
                    data["height"],
                    data["wave"]
                ),
                path: if packet.field_bits("map").is_some() {
                    "map"
                } else {
                    "width"
                }
                .into(),
                ..Default::default()
            });
            if data["player"].is_object() {
                result
                    .events
                    .push(observation(packet, &data["player"], "player/"));
            }
            batch(packet, &data, "buildings", &mut result);
            batch(packet, &data, "entities", &mut result);
        }
        Opcode::STATE_SNAPSHOT => {
            result.traffic = Some("State");
            if data["wave_changed"] == true {
                result.events.push(Activity {
                    kind: "WAVE",
                    text: format!("Wave {} · {} enemies", data["wave"], data["enemies"]),
                    path: "wave".into(),
                    details: &[
                        ("Wave", "wave"),
                        ("Enemies", "enemies"),
                        ("Ticks left", "wave_time"),
                    ],
                    ..Default::default()
                });
            }
            batch(packet, &data, "cores", &mut result);
        }
        Opcode::BLOCK_SNAPSHOT
        | Opcode::BUILD_HEALTH_UPDATE
        | Opcode::FILL_TILE_BLOCKS
        | Opcode::SET_TILE_BLOCKS
        | Opcode::SET_TEAMS => {
            result.traffic = Some("Buildings");
            batch(packet, &data, "buildings", &mut result);
        }
        Opcode::ENTITY_SNAPSHOT | Opcode::UNIT_SPAWN | Opcode::HIDDEN_SNAPSHOT => {
            result.traffic = Some("Entities");
            batch(packet, &data, "entities", &mut result);
        }
        _ if data.get("change").is_some() => {
            if data["change"] != "unchanged" {
                result.events.push(observation(packet, &data, ""));
            }
        }
        _ if Opcode::get_opcode_name(id).is_some() => result.events.push(action(packet, id, &data)),
        _ => {}
    }
    result
}

fn batch(packet: &Packet, data: &Value, key: &str, result: &mut PacketActivity) {
    if let Some(rows) = data[key].as_array() {
        for (i, row) in rows.iter().enumerate() {
            if row["change"] != "unchanged" {
                result
                    .events
                    .push(observation(packet, row, &format!("{key}/{i}/")));
            }
        }
    }
}

fn first_field(packet: &Packet, prefix: &str, keys: &[&str]) -> String {
    keys.iter()
        .map(|key| format!("{prefix}{key}"))
        .find(|key| packet.field_bits(key).is_some())
        .or_else(|| {
            packet
                .metadata
                .offsets_info
                .iter()
                .filter(|(key, _)| key.starts_with(prefix) && packet.field_bits(key).is_some())
                .min_by_key(|(_, field)| field.offset)
                .map(|(key, _)| key.clone())
        })
        .unwrap_or_default()
}

fn participants(event: &mut Activity, row: &Value) {
    for (field, kind) in [
        ("object_id", objects::kind(row)),
        ("player_id", Some("Player")),
        ("building_id", Some("Building")),
        ("item_stack_ids", Some("ItemStack")),
        ("liquid_stack_ids", Some("LiquidStack")),
        ("builder_id", Some("Unit")),
        ("unit_id", Some("Unit")),
        ("unit_ids", Some("Unit")),
        ("target_id", Some("Unit")),
        ("entity_id", None),
    ] {
        let values = row[field]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_else(|| std::slice::from_ref(&row[field]));
        for id in values.iter().filter_map(Value::as_u64) {
            if id != 0 || matches!(field, "object_id" | "player_id") {
                event.participant(
                    id,
                    if id >> 32 == 1 {
                        Some("Building")
                    } else {
                        kind
                    },
                );
            }
        }
    }
    // TypeIO can embed a unit or building reference in a configuration,
    // effect or logic message, including inside an array of typed values.
    for key in ["config", "data", "value", "texture", "params"] {
        if row[key]["tag"].is_number() {
            participants(event, &row[key]);
        }
    }
    if row["tag"] == 22
        && let Some(values) = row["elements"].as_array()
    {
        for value in values {
            participants(event, value);
        }
    }
}

fn observation(packet: &Packet, row: &Value, prefix: &str) -> Activity {
    let id = row["object_id"].as_u64().unwrap_or_default();
    let name = row["name"].as_str().unwrap_or("Entity");
    let position = row["x"]
        .as_f64()
        .zip(row["y"].as_f64())
        .map(|(x, y)| format!("({x:.2}, {y:.2})"));
    let (kind, verb, transition) = match row["change"].as_str() {
        Some("appeared") => ("SPAWN", "appeared", ActivityTransition::Appeared),
        Some("destroyed") => ("DESTROY", "destroyed", ActivityTransition::Destroyed),
        Some("left") => ("LEAVE", "left", ActivityTransition::LeftView),
        Some("picked_up") => ("PICKUP", "picked up", ActivityTransition::LeftView),
        Some("hidden") => ("HIDE", "hidden by fog", ActivityTransition::LeftView),
        _ if row.get("config").is_some() => ("CONFIG", "configured", ActivityTransition::Other),
        _ if row["kind"] == "Team" => ("RESOURCES", "changed", ActivityTransition::Other),
        _ if row["changed_field"] == "mine_tile" => (
            "MINING",
            if row["mine_tile"] == -1 {
                "stopped mining"
            } else {
                "started"
            },
            ActivityTransition::Other,
        ),
        _ if row["changed_field"] == "health" => {
            ("HEALTH", "health changed", ActivityTransition::Other)
        }
        _ if row["changed_field"] == "shooting" => (
            "COMBAT",
            if row["shooting"] == 1 {
                "started firing"
            } else {
                "stopped firing"
            },
            ActivityTransition::Other,
        ),
        _ if matches!(row["changed_field"].as_str(), Some("x" | "y")) => {
            ("MOVEMENT", "moved", ActivityTransition::Other)
        }
        _ if row["changed_field"].as_str().is_some_and(|field| {
            field.starts_with("items")
                || field.starts_with("liquids")
                || field.starts_with("belt")
                || field.starts_with("buffers")
        }) =>
        {
            ("RESOURCES", "contents changed", ActivityTransition::Other)
        }
        _ if row["kind"] == "Building" => ("BUILDING", "updated", ActivityTransition::Other),
        _ => ("SYNC", "updated", ActivityTransition::Other),
    };
    let mut text = format!("{name} {verb}");
    if matches!(kind, "MINING" | "SPAWN")
        && let Some(target) = row.get("mining")
    {
        text.push(' ');
        text.push_str(&objects::mining_label(target));
    }
    if kind == "RESOURCES"
        && let Some(field) = row["changed_field"].as_str()
        && let Some((path, _)) = field.rsplit_once('/')
        && let Some(entry) = row.pointer(&format!("/{path}"))
        && let Some(item) = entry["name"].as_str()
    {
        text.push_str(&format!(" · {item}"));
        if let Some(amount) = entry["amount"].as_f64() {
            text.push_str(&format!(" ×{amount}"));
        }
    }
    if let Some(selected) = row["config"]["name"].as_str() {
        text.push_str(&format!(" · {selected}"));
    } else if kind == "CONFIG" && row["config"]["tag"] == 0 {
        text.push_str(" · cleared");
    }
    if let Some(pos) = &position {
        text.push_str(&format!(" {pos}"));
    }
    if let Some(health) = row["health"].as_f64() {
        text.push_str(&format!(" · {health:.1} HP"));
    }
    let keys: &[&str] = match kind {
        "RESOURCES" => &["items/0/amount", "team"],
        "MINING" => &["mine_tile"],
        "SYNC" => &["x", "health", "object_id"],
        "BUILDING" => &["health", "tile"],
        "PICKUP" if row["kind"] == "Building" => &["tile"],
        "PICKUP" => &["target/id", "unit/id"],
        _ => &["object_id", "tile", "name", "block", "unit/id", "team"],
    };
    // FillTileBlocks encodes one shared block ID and two corners. The derived
    // building positions have no individual offsets in this packet.
    let path = if matches!(
        packet.metadata.opcode,
        PacketOpcode::U8(Opcode::FILL_TILE_BLOCKS)
    ) {
        "block".into()
    } else {
        row["changed_field"]
            .as_str()
            .map(|field| format!("{prefix}{field}"))
            .filter(|field| packet.field_bits(field).is_some())
            .unwrap_or_else(|| first_field(packet, prefix, keys))
    };
    let mut event = Activity {
        kind,
        transition,
        text,
        path,
        details: &[
            ("Name", "name"),
            ("Team", "team"),
            ("Health", "health"),
            ("X", "x"),
            ("Y", "y"),
        ],
        ..Default::default()
    };
    participants(&mut event, row);
    if matches!(event.transition, ActivityTransition::Other) {
        event.group_by(kind, id, name.to_string(), position);
    }
    event
}

fn action(packet: &Packet, id: u8, row: &Value) -> Activity {
    let label = Opcode::get_opcode_name(id).unwrap_or_default();
    let mut text = label.replace('_', " ").to_lowercase();
    let kind = match id {
        Opcode::SEND_MESSAGE
        | Opcode::SEND_MESSAGE_2
        | Opcode::SEND_CHAT_MESSAGE
        | Opcode::PING_LOCATION => {
            text = row["message"]
                .as_str()
                .or_else(|| row["text"].as_str())
                .unwrap_or(&text)
                .to_owned();
            "CHAT"
        }
        Opcode::PLAYER_SPAWN => "SPAWN",
        Opcode::WORLD_DATA_BEGIN
        | Opcode::GAME_OVER
        | Opcode::UPDATE_GAME_OVER
        | Opcode::SECTOR_CAPTURE => "MAP",
        Opcode::CREATE_BULLET | Opcode::LOGIC_EXPLOSION => "COMBAT",
        Opcode::EFFECT | Opcode::EFFECT_2 | Opcode::EFFECT_RELIABLE | Opcode::SPAWN_EFFECT => {
            "EFFECT"
        }
        Opcode::SOUND | Opcode::SOUND_AT | Opcode::PLAY_MUSIC => "SOUND",
        Opcode::CLIENT_PLAN_SNAPSHOT_RECEIVED | Opcode::CLIENT_PLAN_SNAPSHOT => "PLANS",
        Opcode::SET_ITEM
        | Opcode::SET_ITEMS
        | Opcode::CLEAR_ITEMS
        | Opcode::SET_TILE_ITEMS
        | Opcode::SET_TILE_LIQUIDS
        | Opcode::TRANSFER_ITEM_TO
        | Opcode::TRANSFER_ITEM_TO_UNIT
        | Opcode::TRANSFER_ITEM_EFFECT
        | Opcode::TAKE_ITEMS
        | Opcode::SET_LIQUID
        | Opcode::SET_LIQUIDS
        | Opcode::CLEAR_LIQUIDS => "INVENTORY",
        _ => "GAME",
    };
    if kind != "CHAT" {
        for key in [
            "player_name",
            "unit_name",
            "building_name",
            "block_name",
            "item_name",
            "liquid_name",
            "message",
            "text",
        ] {
            if let Some(value) = row[key].as_str() {
                text.push_str(" · ");
                text.push_str(value);
            }
        }
        if let Some(amount) = row["amount"].as_f64() {
            text.push_str(&format!(" ×{amount}"));
        }
    }
    let mut event = Activity {
        kind,
        text,
        path: first_field(
            packet,
            "",
            &[
                "message",
                "text",
                "amount",
                "plan_count",
                "player_id",
                "tile",
                "unit/id",
                "x",
            ],
        ),
        ..Default::default()
    };
    participants(&mut event, row);
    if matches!(
        kind,
        "SOUND" | "EFFECT" | "COMBAT" | "INVENTORY" | "PLANS" | "GAME"
    ) && let Some(&id) = event
        .objects
        .first()
        .or_else(|| matches!(kind, "SOUND" | "EFFECT" | "COMBAT").then_some(&0))
    {
        let name = ["player_name", "unit_name", "building_name"]
            .iter()
            .find_map(|k| row[k].as_str())
            .unwrap_or("");
        event.group_by(label, id, name.to_string(), None);
    }
    event
}

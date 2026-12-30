//! Activity is derived from the exact packet snapshot, never the latest
//! mutable world. A saved session therefore has the same object links.
mod actions;

use super::{catalog, opcodes::Opcode as Op};
use crate::client::prelude::*;
use serde_json::Value;

fn participant(event: &mut Activity, v: &Value) {
    let Some(id) = v["object_id"].as_u64() else {
        return;
    };
    let label = match v["object_type"].as_str() {
        Some("Player") => "Player",
        Some("Mob") => "Mob",
        Some("Pickup") => "Pickup",
        Some("Projectile") => "Projectile",
        Some("Tile") => "Tile",
        Some("Logic gate") => "Logic gate",
        Some("Region") => "Region",
        Some("Settlement") => "Settlement",
        Some("Level event") => "Level event",
        Some("World object") => "World object",
        _ => {
            event.participant(id, None);
            return;
        }
    };
    event.participant(id, Some(label));
}

fn focus(op: u16) -> &'static str {
    match op {
        Op::HIT_MOB => "hit/damage",
        Op::PLAYER_MOVEMENT | Op::MOB_MOVEMENT | Op::MOB_JUMP | Op::PROJECTILE_TARGET_UPDATE => {
            "position/x"
        }
        Op::PROJECTILE_POSITION_UPDATE => "update/position/x",
        Op::LEVEL_DATA | Op::PLAYER_LEVEL_CHANGE => "level/name",
        Op::PLAYER_APPEARANCE | Op::PLAYER_GENERAL | Op::OE_INVENTORY_NAME_UPDATE => "name",
        Op::SPAWN_MOB => "mob_id",
        Op::SPAWN_PROJECTILE => "projectile_id",
        Op::SPAWN_PICKUP_ENTITY => "spawn/stack/item_id",
        Op::PICKUP_ITEM_ENTITY_PICKUP => "amount",
        Op::PICKUP_ENTITY_TARGET => "target/position/x",
        Op::MOB_HEALTH | Op::MOB_USE_LIFE => "health",
        Op::MOB_MANA | Op::MOB_USE_MANA => "mana",
        Op::MOB_RESILIENCE => "resilience",
        Op::CHANGE_OBJECT | Op::PLACE_OBJECT => "block_id",
        Op::CHANGE_TILE | Op::PLACE_TILE => "tile_id",
        Op::TILE_DAMAGE | Op::OBJECT_DAMAGE => "added_damage",
        Op::TILE_DESTROYED => "destroyed_id",
        Op::PLAYER_INVENTORY_SLOT | Op::MOB_INVENTORY_UPDATE | Op::OE_INVENTORY_UPDATE => {
            "stack/item_id"
        }
        Op::SHOW_ATTACK | Op::SHOW_ATTACK_ONLY_ITEM => "weapon/item_id",
        Op::CHAT_MESSAGE | Op::MOB_CHAT => "message/text",
        _ => "object_id",
    }
}

fn caption(v: &Value) -> String {
    let name = v["object_name"]
        .as_str()
        .or_else(|| v["level"]["name"].as_str())
        .unwrap_or_default();
    let mut parts = Vec::<String>::new();
    if !name.is_empty() {
        parts.push(name.to_owned());
    }
    if let Some(old) = v["previous_tile"].as_str().filter(|old| *old != name) {
        parts.push(format!("was {old}"));
    }
    if let Some(text) = v["message"]["text"]
        .as_str()
        .or_else(|| v["message"]["key"].as_str())
    {
        parts.push(text.into());
    }
    if let Some(damage) = v["hit"]["damage"].as_i64() {
        parts.push(format!("{damage} damage"));
    }
    if let Some(hp) = v["health_before"].as_i64() {
        parts.push(format!("{hp} HP before"));
    }
    if let Some(health) = v["health"].as_i64() {
        parts.push(format!("{health} HP"));
    }
    if let Some(item) = v["stack"]["item"]
        .as_str()
        .or_else(|| v["weapon"]["item"].as_str())
        .or_else(|| v["item"].as_str())
        && item != name
    {
        parts.push(item.into());
    }
    if let Some(n) = v["amount"]
        .as_i64()
        .or_else(|| v["stack"]["amount"].as_i64())
        .or_else(|| v["spawn"]["stack"]["amount"].as_i64())
    {
        parts.push(format!("×{n}"));
    }
    if let Some(attacker) = v["attacker"]["object_name"].as_str() {
        parts.push(format!("from {attacker}"));
    }
    if let Some(id) = v["entry_id"].as_i64() {
        parts.push(format!("Entry {id}"));
    }
    if let Some(x) = v["tile_x"].as_i64()
        && let Some(y) = v["tile_y"].as_i64()
    {
        parts.push(format!("({x}, {y})"));
    }
    if let Some(p) = v.get("position").or_else(|| v["update"].get("position"))
        && let (Some(x), Some(y)) = (p["x"].as_f64(), p["y"].as_f64())
    {
        parts.push(format!("({x:.1}, {y:.1})"));
    }
    if let Some(reason) = v["reason"].as_str() {
        parts.push(reason.to_owned());
    }
    if let Some(name) = v["effect"]["buff"].as_str() {
        parts.push(name.to_owned());
    }
    if let Some(value) = v["player"]["object_name"].as_str() {
        parts.push(value.to_owned());
    }
    if let Some(level) = v["level"]["name"].as_str().filter(|level| *level != name) {
        parts.push(level.to_owned());
    }
    if parts.is_empty() {
        for field in [
            "title",
            "event",
            "name",
            "buff",
            "item",
            "action",
            "slot",
            "mob_uid",
            "projectile_uid",
            "pickup_uid",
            "quest_uid",
            "recipe_id",
            "container_id",
            "count",
            "ability_uid",
            "world_time_ms",
        ] {
            if let Some(value) = v.get(field) {
                parts.push(if let Some(s) = value.as_str() {
                    s.to_owned()
                } else {
                    format!("{} {value}", field.replace('_', " "))
                });
                break;
            }
        }
    }
    parts.join(" · ")
}

fn emit(result: &mut PacketActivity, v: &Value, kind: &'static str, path: String, only: bool) {
    let mut event = Activity {
        kind,
        path,
        text: caption(v),
        object_only: only,
        details: &[
            ("Name", "object_name"),
            ("Position", "position"),
            ("Health", "health"),
            ("HP before", "health_before"),
            ("Damage", "hit/damage"),
            ("Attacker", "attacker"),
            ("Target", "target"),
            ("Item", "stack"),
            ("Layer", "layer"),
            ("Level", "level/name"),
        ],
        transition: match v["transition"].as_str() {
            Some("appeared") => ActivityTransition::Appeared,
            Some("left") => ActivityTransition::LeftView,
            Some("destroyed") => ActivityTransition::Destroyed,
            _ => ActivityTransition::Other,
        },
        ..Default::default()
    };
    participant(&mut event, v);
    for also in v["affected"].as_array().into_iter().flatten().skip(1) {
        participant(&mut event, also);
    }
    for role in [
        "attacker",
        "target",
        "player",
        "owner",
        "rider",
        "mount",
        "user",
        "following",
    ] {
        participant(&mut event, &v[role]);
    }
    if let (Some(id), Some(name)) = (v["object_id"].as_u64(), v["object_name"].as_str()) {
        if v["identified"] == true {
            result.identified = Some((id, name.to_owned()));
        }
        if name.starts_with("Player in slot ")
            || name.starts_with("Mob #")
            || name.starts_with("Projectile #")
            || name.starts_with("Pickup #")
        {
            event.awaiting_name = Some(id);
        }
        let pos = [
            "position",
            "spawn/position",
            "update/position",
            "target/position",
        ]
        .iter()
        .find_map(|field| {
            let p = v.pointer(&format!("/{field}"))?;
            Some(format!("{:.0}, {:.0}", p["x"].as_f64()?, p["y"].as_f64()?))
        });
        event.group_by(kind, id, name.to_owned(), pos);
    }
    result.events.push(event);
}

fn departures(result: &mut PacketActivity, v: &Value, path: &str) {
    for item in v["left_view"].as_array().into_iter().flatten() {
        emit(result, item, "Left view", path.to_owned(), true);
    }
}

fn snapshot(result: &mut PacketActivity, region: &Value, prefix: &str) {
    if region["outside_view"] == true {
        return;
    }
    let path = format!("{prefix}region_x");
    emit(result, region, "Region snapshot", path.clone(), false);
    departures(result, region, &path);
    for tile in region["observed_tiles"].as_array().into_iter().flatten() {
        let path = format!("{prefix}data/tile_ids/{}", tile["index"]);
        emit(result, tile, "Region contents", path, true);
    }
    // Initial contents are visible for the individual object and its
    // history, without thousands of misleading placement events.
    for &layer in catalog::OBJECT_LAYER.iter().chain(["gates"].iter()) {
        for (i, row) in region["data"][layer]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let field = if layer == "gates" {
                "gate_id"
            } else {
                "block_id"
            };
            let path = format!("{prefix}data/{layer}/{i}/{field}");
            emit(result, row, "Region contents", path.clone(), true);
            departures(result, row, &path);
        }
    }
}

pub(super) fn collect(packet: &Packet) -> PacketActivity {
    let mut result = PacketActivity::default();
    let Ok(op) = u16::try_from(&packet.metadata.opcode) else {
        return result;
    };
    let Ok(root) = serde_json::from_str::<Value>(&packet.content.json) else {
        return result;
    };
    if root["outside_view"] == true
        || op == Op::DISCONNECT
            && (root["slot"] == 255 || root["code"] == 8 && root["object_id"].is_null())
    {
        return result;
    }
    if op == Op::REGION_DATA {
        snapshot(&mut result, &root, "");
        return result;
    }
    if matches!(op, Op::LEVEL_DATA | Op::REGIONS_DATA) {
        for (i, region) in root["regions"].as_array().into_iter().flatten().enumerate() {
            snapshot(&mut result, region, &format!("regions/{i}/"));
        }
        if op == Op::REGIONS_DATA {
            return result;
        }
    }
    if op == Op::CHANGE_OBJECTS
        && let Some(layers) = root["layers"].as_array().filter(|v| !v.is_empty())
    {
        for layer in layers {
            let path = format!("block_ids/{}", layer["layer"]);
            emit(&mut result, layer, "Object changed", path.clone(), false);
            departures(&mut result, layer, &path);
        }
        return result;
    }
    let preferred = focus(op);
    let path = if packet.field_bits(preferred).is_some() {
        preferred
    } else {
        // Stable fallback for optional fields, independent of HashMap order.
        packet
            .metadata
            .offsets_info
            .keys()
            .filter(|k| packet.field_bits(k).is_some())
            .min_by_key(|k| (packet.metadata.offsets_info[*k].offset, k.as_str()))
            .map_or("", String::as_str)
    };
    departures(&mut result, &root, path);
    if let Some(mut kind) = actions::label(op) {
        if op == Op::DEATH && root["death"] == false {
            kind = "Mob left";
        }
        if op == Op::TILE_DESTROYED && root["is_tile"] == false {
            kind = "Object destroyed";
        }
        emit(
            &mut result,
            &root,
            kind,
            path.to_owned(),
            op == Op::PLAYER_SYNC,
        );
    }
    result
}

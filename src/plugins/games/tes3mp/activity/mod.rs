//! Reconstruct Activity from the packet snapshot. Live state may already
//! refer to a different cell or a subsequent connection.
mod actions;

use super::{
    events::{cell_label, position},
    opcodes::Opcode as Op,
};
use crate::client::prelude::*;
use serde_json::Value;

fn participant(event: &mut Activity, v: &Value) {
    let Some(id) = v["object_id"].as_u64() else {
        return;
    };
    let label = match v["object_type"].as_str() {
        Some("Player") => "Player",
        Some("Actor") => "Actor",
        Some("Container") => "Container",
        Some("Door") => "Door",
        _ => "Reference",
    };
    event.participant(id, Some(label));
}

fn title(v: &Value) -> Option<&str> {
    ["object_name", "name", "ref_id"]
        .iter()
        .find_map(|k| v[*k].as_str().filter(|s| !s.is_empty()))
}

fn summary(op: u8, root: &Value, row: &Value, field: &str) -> Option<String> {
    match op {
        Op::ID_ACTOR_CELL_CHANGE => cell_label(&row["new_cell"]),
        Op::ID_PLAYER_CELL_CHANGE
        | Op::ID_PLAYER_CELL_STATE
        | Op::ID_CELL_RESET
        | Op::ID_ACTOR_AUTHORITY => cell_label(&row["cell"]),
        Op::ID_PLAYER_POSITION
        | Op::ID_ACTOR_POSITION
        | Op::ID_OBJECT_MOVE
        | Op::ID_OBJECT_PLACE
        | Op::ID_OBJECT_SPAWN => {
            position(&row["position"]).map(|[x, y, z]| format!("({x:.1}, {y:.1}, {z:.1})"))
        }
        Op::ID_PLAYER_EQUIPMENT | Op::ID_ACTOR_EQUIPMENT => {
            let slots = row["equipment"].as_array()?;
            let first = slots
                .iter()
                .find(|item| item["ref_id"] != "")
                .or_else(|| slots.first())?;
            let what = first["ref_id"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or("empty");
            Some(format!("slot {} · {what}", first["slot"]))
        }
        Op::ID_OBJECT_ACTIVATE => title(&row["activator"]).map(|s| format!("by {s}")),
        Op::ID_OBJECT_HIT => title(&row["attacker"]).map(|s| format!("by {s}")),
        Op::ID_ACTOR_ATTACK | Op::ID_PLAYER_ATTACK => {
            title(&row["target"]).map(|s| format!("→ {s}"))
        }
        Op::ID_ACTOR_DEATH | Op::ID_PLAYER_DEATH => {
            title(&row["killer"]).map(|s| format!("by {s}"))
        }
        Op::ID_WORLD_WEATHER => Some(format!(
            "{} · {} → {}",
            row["region"].as_str()?,
            row["current"],
            row["next"]
        )),
        Op::ID_WORLD_KILL_COUNT => Some(format!("{} · {}", row["ref_id"].as_str()?, row["number"])),
        Op::ID_WORLD_MAP => Some(format!("[{}, {}]", row["x"], row["y"])),
        Op::ID_WORLD_DESTINATION_OVERRIDE => Some(format!(
            "{} → {}",
            row["from"].as_str()?,
            row["to"].as_str()?
        )),
        Op::ID_RECORD_DYNAMIC => Some(format!(
            "{} ×{}",
            row["record_kind"].as_str().unwrap_or("Records"),
            row["count"]
        )),
        Op::ID_GAME_SETTINGS => Some(format!(
            "difficulty {} · {} Hz",
            row["difficulty"], row["physics_fps"]
        )),
        Op::ID_CLIENT_SCRIPT_SETTINGS => Some(format!(
            "{} scripts · {} globals",
            row["scripts_count"], row["globals_count"]
        )),
        Op::ID_WORLD_COLLISION_OVERRIDE => Some(format!("{} enforced records", row["count"])),
        Op::ID_PLAYER_BASEINFO => row["race"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        Op::ID_PLAYER_LEVEL => Some(format!(
            "level {} · progress {}",
            row["level"], row["progress"]
        )),
        Op::ID_OBJECT_LOCK => Some(format!("level {}", row["lock_level"])),
        Op::ID_PLAYER_ATTRIBUTE
        | Op::ID_PLAYER_SKILL
        | Op::ID_PLAYER_STATS_DYNAMIC
        | Op::ID_ACTOR_STATS_DYNAMIC => {
            let key = match op {
                Op::ID_PLAYER_ATTRIBUTE => "attributes",
                Op::ID_PLAYER_SKILL => "skills",
                Op::ID_ACTOR_STATS_DYNAMIC => "stats",
                _ => "dynamic_stats",
            };
            let data = row[key].as_array()?;
            if matches!(op, Op::ID_PLAYER_STATS_DYNAMIC | Op::ID_ACTOR_STATS_DYNAMIC) {
                Some(
                    data.iter()
                        .enumerate()
                        .filter_map(|(i, part)| {
                            let index = part["index"].as_u64().unwrap_or(i as u64) as usize;
                            let label = ["HP", "Magicka", "Fatigue"].get(index)?;
                            let current = part.get("stat").unwrap_or(part)["current"].as_f64()?;
                            Some(format!("{label} {current:.0}"))
                        })
                        .collect::<Vec<_>>()
                        .join(" · "),
                )
            } else {
                Some(format!("{} {key}", data.len()))
            }
        }
        Op::ID_CONSOLE_COMMAND => root["command"].as_str().map(str::to_owned),
        _ => {
            let v = row.pointer(&format!("/{field}"))?;
            match v {
                Value::String(s) if !s.is_empty() && field != "ref_id" && field != "name" => {
                    Some(s.clone())
                }
                Value::Number(n) => Some(n.to_string()),
                _ => None,
            }
        }
    }
}

fn focus(packet: &Packet, root: &Value, row: &Value, prefix: &str, field: &str) -> Option<String> {
    let mut key = field.to_owned();
    if field == "equipment/0/ref_id"
        && let Some(slot) = row["equipment"]
            .as_array()
            .and_then(|v| v.iter().position(|item| item["ref_id"] != ""))
    {
        key = format!("equipment/{slot}/ref_id");
    }
    // Exterior cells often have no name on the wire. Link their grid X.
    if let Some(cell) = field.strip_suffix("/name")
        && row[cell]["interior"] == false
    {
        key = format!("{cell}/data/x");
    }
    for candidate in [
        key.as_str(),
        "ref_id",
        "ref_num",
        "guid",
        "count",
        "action",
        "/count",
        "/guid",
    ] {
        let path = match candidate.strip_prefix('/') {
            Some(path) => path.to_owned(),
            None => format!("{prefix}{candidate}"),
        };
        if packet.field_bits(&path).is_some() && root.pointer(&format!("/{path}")).is_some() {
            return Some(path);
        }
    }
    None
}

fn observe(
    result: &mut PacketActivity,
    packet: &Packet,
    op: u8,
    root: &Value,
    row: &Value,
    prefix: &str,
) {
    let Some((kind, field)) = actions::action(op, root, row) else {
        return;
    };
    let Some(path) = focus(packet, root, row, prefix, field) else {
        return;
    };
    let subject = if op == Op::ID_PLAYER_CELL_STATE {
        root
    } else {
        row
    };
    let mut event = Activity {
        kind,
        path,
        details: &[
            ("Name", "object_name"),
            ("Cell", "/cell"),
            ("Destination", "new_cell"),
            ("Position", "position"),
            ("Source", "activator"),
            ("Target", "target"),
            ("Reference", "ref_id"),
        ],
        transition: match row["transition"].as_str() {
            Some("appeared") => ActivityTransition::Appeared,
            Some("left") => ActivityTransition::LeftView,
            Some("destroyed") => ActivityTransition::Destroyed,
            _ => ActivityTransition::Other,
        },
        ..Default::default()
    };
    participant(&mut event, subject);
    for role in ["activator", "attacker", "target", "killer", "master"] {
        participant(&mut event, &row[role]);
    }
    for related in ["allies", "removed", "spells"] {
        for other in row[related].as_array().into_iter().flatten() {
            participant(
                &mut event,
                if related == "spells" {
                    &other["caster"]
                } else {
                    other
                },
            );
        }
    }
    let name = title(subject).unwrap_or_default();
    let mut parts = vec![];
    let detail = summary(op, root, row, field);
    // History prepends a late identity to the first appearance. Keep its
    // original location useful without repeating an entire fallback label.
    let anonymous = matches!(event.transition, ActivityTransition::Appeared)
        && !["name", "ref_id"]
            .iter()
            .any(|&k| subject[k].as_str().is_some_and(|s| !s.is_empty()));
    if anonymous && detail.is_some() {
        if let Some(guid) = subject["guid"].as_u64() {
            parts.push(format!("GUID {guid}"));
        } else if let Some(number) = subject["ref_num"].as_u64() {
            parts.push(format!("ref {number}"));
        }
    } else if !name.is_empty() {
        parts.push(name.to_owned());
    }
    if let Some(detail) = detail
        && !detail.is_empty()
        && !name.ends_with(&detail)
    {
        parts.push(
            detail
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(180)
                .collect(),
        );
    }
    if parts.is_empty() {
        parts.push(
            row.get("count")
                .map_or_else(|| kind.into(), |count| format!("Count {count}")),
        );
    }
    event.text = parts.join(" · ");
    if let Some(id) = subject["object_id"].as_u64() {
        if anonymous {
            event.awaiting_name = Some(id);
        }
        if matches!(op, Op::ID_PLAYER_BASEINFO | Op::ID_ACTOR_LIST) && !name.is_empty() {
            result.identified = Some((id, name.to_owned()));
        }
        if matches!(
            op,
            Op::ID_PLAYER_POSITION
                | Op::ID_ACTOR_POSITION
                | Op::ID_OBJECT_MOVE
                | Op::ID_PLAYER_EQUIPMENT
                | Op::ID_ACTOR_EQUIPMENT
                | Op::ID_ACTOR_STATS_DYNAMIC
                | Op::ID_PLAYER_STATS_DYNAMIC
                | Op::ID_PLAYER_SKILL
                | Op::ID_PLAYER_ATTRIBUTE
                | Op::ID_ACTOR_ANIM_FLAGS
                | Op::ID_PLAYER_ANIM_FLAGS
                | Op::ID_PLAYER_MOMENTUM
                | Op::ID_PLAYER_ANIM_PLAY
                | Op::ID_ACTOR_ANIM_PLAY
                | Op::ID_OBJECT_ANIM_PLAY
                | Op::ID_OBJECT_ROTATE
                | Op::ID_ACTOR_ATTACK
                | Op::ID_PLAYER_ATTACK
                | Op::ID_OBJECT_HIT
                | Op::ID_PLAYER_CAST
                | Op::ID_ACTOR_CAST
                | Op::ID_OBJECT_SOUND
                | Op::ID_ACTOR_AI
                | Op::ID_PLAYER_INVENTORY
                | Op::ID_CONTAINER
                | Op::ID_ACTOR_LIST
                | Op::ID_CLIENT_SCRIPT_LOCAL
        ) {
            let coords =
                position(&row["position"]).map(|[x, y, z]| format!("{x:.1}, {y:.1}, {z:.1}"));
            event.group_by(kind, id, name.to_owned(), coords);
        }
    }
    result.events.push(event);
}

pub(super) fn collect(packet: &Packet) -> PacketActivity {
    let mut result = PacketActivity::default();
    let Ok(op) = u8::try_from(&packet.metadata.opcode) else {
        return result;
    };
    let Ok(root) = serde_json::from_str::<Value>(&packet.content.json) else {
        return result;
    };
    if root["request"] == true
        || matches!(op, Op::ID_ACTOR_LIST | Op::ID_CONTAINER) && root["action"] == 3
    {
        return result;
    }
    for list in [
        "actors",
        "objects",
        "cells",
        "tiles",
        "kills",
        "overrides",
        "globals",
    ] {
        if list == "globals" && op != Op::ID_CLIENT_SCRIPT_GLOBAL {
            continue;
        }
        let Some(rows) = root[list].as_array().filter(|a| !a.is_empty()) else {
            continue;
        };
        for (i, row) in rows.iter().enumerate() {
            observe(&mut result, packet, op, &root, row, &format!("{list}/{i}/"));
        }
        return result;
    }
    observe(&mut result, packet, op, &root, &root, "");
    result
}

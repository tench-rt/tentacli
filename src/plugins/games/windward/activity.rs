use serde_json::Value;

use super::objects;
use super::opcodes::{Call, Method, Opcode};
use crate::client::prelude::*;

pub(super) fn collect(packet: &Packet) -> PacketActivity {
    let mut result = PacketActivity::default();
    let PacketOpcode::U8(opcode) = packet.metadata.opcode else {
        return result;
    };
    if packet.metadata.packet_type != PacketType::Incoming {
        return result;
    }
    let Ok(data) = serde_json::from_str::<Value>(&packet.content.json) else {
        return result;
    };

    // Preserve each record's own subject and offsets. A player with ID 7,
    // a town with UID 7 and zone 7 are three different filter targets.
    match opcode {
        Opcode::RESPONSE_DESTROY => batch(packet, &data, "removed", "REMOVE", "uid", &mut result),
        Opcode::RESPONSE_CHANNEL_LIST => {
            batch(packet, &data, "channels", "ZONE", "channel_id", &mut result)
        }
        Opcode::RESPONSE_JOINING_CHANNEL => {
            result
                .events
                .push(event(packet, &data, "", "ZONE", "channel_id"));
            batch(packet, &data, "players", "PLAYER", "nickname", &mut result);
        }
        _ => {
            let Some((kind, field)) = action(opcode, &data) else {
                return result;
            };
            if matches!(kind, "NAME" | "PLAYER" | "SPAWN")
                && let (Some(id), Some(label)) = (data["object_id"].as_u64(), data["name"].as_str())
                && (data["unit_name"].is_string() || data["nickname"].is_string())
            {
                result.identified = Some((id, label.to_owned()));
            }
            if matches!(kind, "MOVEMENT" | "HEALTH" | "FIRE" | "STEERING" | "DAMAGE") {
                result.traffic = Some(kind);
            }
            result.events.push(event(packet, &data, "", kind, field));
        }
    }
    result
}

fn batch(
    packet: &Packet,
    row: &Value,
    field: &str,
    kind: &'static str,
    focus: &str,
    result: &mut PacketActivity,
) {
    if let Some(entries) = row[field].as_array() {
        for (index, entry) in entries.iter().enumerate() {
            result.events.push(event(
                packet,
                entry,
                &format!("{field}/{index}/"),
                kind,
                focus,
            ));
        }
    }
}

fn action(op: u8, row: &Value) -> Option<(&'static str, &'static str)> {
    use Opcode as Op;
    Some(match op {
        Op::PLAYER_CONNECTED | Op::RESPONSE_PLAYER_JOINED => ("PLAYER", "nickname"),
        Op::RESPONSE_RENAME_PLAYER => ("NAME", "nickname"),
        Op::SYNC_PLAYER_DATA if row["observer_changed"] == true => ("SPECTATOR", "data"),
        Op::SYNC_PLAYER_DATA => ("PROFILE", "data"),
        Op::RESPONSE_PLAYER_LEFT | Op::PLAYER_DISCONNECTED => ("LEAVE", "player_id"),
        Op::RESPONSE_JOIN_CHANNEL => (
            "JOIN",
            if row["reason"].is_string() {
                "reason"
            } else {
                "success"
            },
        ),
        Op::RESPONSE_LEAVE_CHANNEL => ("LEAVE", "channel_id"),
        Op::RESPONSE_LOAD_LEVEL => ("LEVEL", "level"),
        Op::RESPONSE_SET_HOST => ("HOST", "player_id"),
        Op::RESPONSE_LOCK_CHANNEL => ("ZONE", "locked"),
        Op::RESPONSE_SET_CHANNEL_DATA => ("ZONE", "info"),
        Op::RESPONSE_CREATE => (
            "SPAWN",
            // A player ship inherits the captain's name from the roster.
            // Its own creation packet only carries the UID and prefab.
            if row["unit_name"].is_string() && row["uses_captain_name"] != true {
                "unit_name"
            } else {
                "uid"
            },
        ),
        Op::FORWARD_TO_ALL
        | Op::FORWARD_TO_ALL_SAVED
        | Op::FORWARD_TO_OTHERS
        | Op::FORWARD_TO_OTHERS_SAVED
        | Op::FORWARD_TO_HOST
        | Op::FORWARD_TO_PLAYER
        | Op::FORWARD_TO_PLAYER_SAVED
        | Op::BROADCAST
        | Op::BROADCAST_ADMIN
        | Op::FORWARD_BY_NAME => return remote(row),
        // Login, options sent by the server, pings and transport control
        // stay in Packets. Only gameplay calls go into the activity stream.
        _ => return None,
    })
}

fn remote(row: &Value) -> Option<(&'static str, &'static str)> {
    Some(match u8::try_from(row["function_id"].as_u64()?).ok()? {
        Call::SHIP_MOVE | Call::LAND_MOVE => ("MOVEMENT", "x"),
        Call::AIR_MOVE | Call::VEHICLE_MOVE | Call::RIGID_BODY => ("MOVEMENT", "position/0"),
        Call::HEALTH => ("HEALTH", "health"),
        Call::ADJUST_HP => ("DAMAGE", "health_delta"),
        Call::FIRE | Call::FIRE_PREFAB => ("FIRE", "damage"),
        Call::BUFF => ("BUFF", "buff_name"),
        Call::BUFFS => ("BUFFS", "buffs"),
        Call::AIM => ("AIM", "aim_direction/0"),
        Call::STEERING => ("STEERING", "move_axis/0"),
        0 => match row["method"].as_str()? {
            Method::FACTION => ("OWNERSHIP", "faction_id"),
            Method::CAPTURE => ("CAPTURE", "capturing_faction"),
            Method::CAPTURE_LEGACY => ("CAPTURE", "previous_faction"),
            Method::CONTROL => ("CONTROL", "control"),
            Method::TOWN | Method::TOWN_V1 | Method::TOWN_V2 => ("TOWN", "town_size"),
            Method::TOWN_PROGRESS => ("GROWTH", "tasks_needed"),
            Method::RENAME => ("NAME", "unit_name"),
            Method::DISCOVERY => ("DISCOVERY", "discovered"),
            Method::KILLS => ("KILLS", "kills"),
            Method::KILL => ("KILL", "victim"),
            Method::REPAIR => ("REPAIR", "repair_target"),
            Method::STATE => ("MOVEMENT", "position/0"),
            Method::MAP => ("MAP", "size"),
            Method::REGION => ("ZONE", "cell/id"),
            Method::OPTIONS => ("RULES", "options"),
            Method::MAP_LOCK => ("MAP", "world_locked"),
            Method::ZONE_DATA => ("ZONE", "info"),
            Method::WIND => ("WIND", "wind_angle"),
            Method::LEVEL => ("LEVEL", "challenge_level"),
            Method::NOISE => ("TERRAIN", "terrain_seeds"),
            Method::REWARD => ("REWARD", "reward_multiplier"),
            Method::READY => ("ZONE", "method"),
            Method::RAID => ("RAID", "raid_start"),
            Method::WAR => ("WAR", "war"),
            Method::WAR_STATE => ("WAR", "requested_war"),
            Method::WAR_START => ("WAR", "challenger"),
            Method::WAR_END => ("WAR", "winner"),
            Method::AFK => ("PLAYER", "away"),
            Method::READY_TO_RESPAWN => ("READY", "ready_to_respawn"),
            Method::RESPAWN => ("RESPAWN", "position/0"),
            Method::OBJECT_DATA => ("STATE", "state"),
            Method::REGIONAL_DATA => ("PROFILE", "regional_data"),
            Method::SUMMARY => ("STATS", "total_damage"),
            Method::START_FACTION => ("PLAYER", "starting_faction"),
            Method::LOCAL
            | Method::LOCAL_ALT
            | Method::GLOBAL
            | Method::GLOBAL_ALT
            | Method::WHISPER
            | Method::NOTICE => ("CHAT", "text"),
            Method::SHIP_TIME | Method::START_TIME | "OnSetPing" => return None,
            method if super::calls::account_data(method) => return None,
            _ => ("CALL", "method"),
        },
        _ => ("CALL", "function_id"),
    })
}

fn event(packet: &Packet, row: &Value, prefix: &str, kind: &'static str, field: &str) -> Activity {
    let id = row["object_id"].as_u64();
    let label = row["name"]
        .as_str()
        .or_else(|| row["nickname"].as_str())
        .unwrap_or_default();
    let transition = match row["change"].as_str() {
        Some("appeared") => ActivityTransition::Appeared,
        Some("destroyed") => ActivityTransition::Destroyed,
        Some("left") => ActivityTransition::LeftView,
        _ => ActivityTransition::Other,
    };
    let position = row["x"]
        .as_f64()
        .zip(row["z"].as_f64())
        .map(|(x, z)| format!("({x:.1}, {z:.1})"));
    let summary = match kind {
        "MOVEMENT" => position.clone().unwrap_or_default(),
        "READY" if row["ready_to_respawn"] == 1 => "waiting for a spawn point".to_owned(),
        "READY" => "no longer waiting for a spawn point".to_owned(),
        "RESPAWN" => position
            .clone()
            .unwrap_or_else(|| "host assigned a spawn point".to_owned()),
        "SPAWN" => row["prefab"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| format!("prefab {}", row["prefab_index"])),
        "REMOVE" => format!("removed UID {}", row["uid"]),
        "OWNERSHIP" => format!("faction {}", row["faction_id"]),
        "CAPTURE" if row["capturing_faction"].is_number() => format!(
            "faction {} → {}",
            row["previous_faction"], row["capturing_faction"]
        ),
        "FIRE" => format!("base damage {}", row["damage"]),
        "HEALTH" => format!(
            "{:.1}% / {:.1}%",
            number(row, "health") * 100.,
            number(row, "secondary_health") * 100.
        ),
        "DAMAGE" => format!(
            "{:+.1}% / {:+.1}%",
            number(row, "health_delta") * 100.,
            number(row, "secondary_delta") * 100.
        ),
        "WIND" => format!(
            "{:.1}° · strength {:.2}",
            number(row, "wind_angle"),
            number(row, "wind_strength")
        ),
        "TOWN" => format!("size {}", row["town_size"]),
        "STATS" => format!(
            "{} kills, {} deaths, {} captures",
            row["kills"], row["deaths"], row["captures"]
        ),
        "KILL" => format!(
            "{} → {}",
            row["victor"].as_str().unwrap_or_default(),
            row["victim"].as_str().unwrap_or_default()
        ),
        "REPAIR" if row["repair_target"] == -1 => "repair stopped".to_owned(),
        "CHAT" => row["text"].as_str().unwrap_or_default().to_owned(),
        "PLAYER" | "PROFILE" if row["observer"] == true => "spectator".to_owned(),
        "SPECTATOR" if row["observer"] == true => "entered spectator mode".to_owned(),
        "SPECTATOR" => "left spectator mode".to_owned(),
        "HOST" => format!("host player {}", row["player_id"]),
        "JOIN" if row["success"] == 0 => row["reason"].as_str().unwrap_or_default().to_owned(),
        "ZONE" if row["population"].is_number() => format!("{} players", row["population"]),
        "CALL" => row["method"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| format!("RFC {}", row["function_id"])),
        _ => row["opcode_meaning"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| packet.metadata.packet_name.replace('_', " ").to_lowercase()),
    };
    // /obs changes a single boolean in the replacement profile. Point
    // to the actual child, whose index depends on the player's data.
    let path = if kind == "SPECTATOR"
        && let Some(index) = row["data"]["children"]
            .as_array()
            .and_then(|children| children.iter().rposition(|node| node["name"] == "observer"))
    {
        format!("data/children/{index}/value")
    } else {
        format!("{prefix}{field}")
    };
    let path = if packet.field_bits(&path).is_some() {
        path
    } else {
        // A computed name or a null argument has no bytes. Stay within
        // the current record, especially for repeated player/object IDs.
        packet
            .metadata
            .offsets_info
            .iter()
            .filter(|(p, _)| p.starts_with(prefix) && packet.field_bits(p).is_some())
            .min_by_key(|(_, span)| span.offset)
            .map(|(p, _)| p.clone())
            .unwrap_or_default()
    };
    let mut event = Activity {
        kind,
        transition,
        path,
        text: if label.is_empty() {
            summary
        } else {
            format!("{label} · {summary}")
        },
        details: &[
            ("Name", "name"),
            ("UID", "uid"),
            ("Faction", "faction_id"),
            ("Player", "player_id"),
            ("X", "x"),
            ("Z", "z"),
            ("Health", "health"),
            ("Damage", "damage"),
        ],
        ..Default::default()
    };
    if let Some(id) = id {
        event.participant(id, objects::kind(row));
        if transition == ActivityTransition::Appeared
            && !row["unit_name"].is_string()
            && !row["nickname"].is_string()
        {
            event.awaiting_name = Some(id);
        }
        if transition == ActivityTransition::Other
            && matches!(
                kind,
                "MOVEMENT"
                    | "STEERING"
                    | "HEALTH"
                    | "FIRE"
                    | "DAMAGE"
                    | "AIM"
                    | "CONTROL"
                    | "WIND"
                    | "STATS"
                    | "BUFFS"
                    | "TOWN"
                    | "PROFILE"
            )
        {
            event.group_by(kind, id, label.to_owned(), position);
        }
    }
    if let Some(others) = row["participants"].as_array() {
        for other in others {
            if let Some(id) = other["object_id"].as_u64() {
                event.participant(id, objects::kind(other));
            }
        }
    }
    event
}

fn number(row: &Value, field: &str) -> f64 {
    row[field].as_f64().unwrap_or_default()
}

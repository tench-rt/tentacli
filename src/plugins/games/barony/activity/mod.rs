//! Activity uses only the fields recorded with each packet. A restart can
//! reuse UIDs before the viewer has rendered the previous level.
use serde_json::Value;

use super::events::{self, EventTracker};
use super::frame;
use super::opcodes::Opcode;
use crate::client::{Activity, ActivityTransition, Packet, PacketActivity, PacketType};

mod summary;
#[cfg(test)]
mod tests;

pub(super) fn collect(packet: &Packet) -> PacketActivity {
    let mut result = PacketActivity::default();
    let Some(tag) = frame::tag(&packet.metadata.opcode) else {
        return result;
    };
    // Latency, discovery, preference synchronization and entity probes are
    // transport traffic. PMAP, in contrast, is a player's minimap marker.
    if matches!(
        tag,
        Opcode::SAFE
            | Opcode::GOTP
            | Opcode::KPAL
            | Opcode::PING
            | Opcode::PNGU
            | Opcode::PNGR
            | Opcode::SCAN
            | Opcode::GPPR
            | Opcode::GPPU
            | Opcode::ENTE
            | Opcode::NOUP
    ) {
        return result;
    }
    let Some(meaning) = Opcode::opcode_meaning(tag, packet.metadata.packet_type) else {
        return result;
    };
    let Ok(data) = serde_json::from_str::<Value>(&packet.content.json) else {
        return result;
    };
    let outgoing = packet.metadata.packet_type == PacketType::Outgoing;
    let wrapped = frame::reliable(&packet.metadata.opcode);
    let (row, prefix) = if wrapped {
        (&data["packet"], "packet/")
    } else {
        (&data, "")
    };
    if data["retransmission"] == true
        || (!outgoing && wrapped && data["sender"] != 0)
        || row["stale_entity_update"] == true
        || row["event"]["state_unchanged"] == true
        || row["event"]["type"] == "level.snapshot"
    {
        return result;
    }

    // Some known commands have no verified field layout yet. Keep the
    // description and the actual bytes without attributing them to an actor.
    let events = &mut result.events;
    if row["decoded"] == false {
        events.push(Activity {
            kind: if outgoing { "REQUEST" } else { "GAME" },
            text: meaning.into(),
            path: format!(
                "{prefix}{}",
                if row.get("payload_hex").is_some() {
                    "payload_hex"
                } else {
                    "opcode_meaning"
                }
            ),
            ..Default::default()
        });
        return result;
    }

    if tag == Opcode::STAT
        && let Some(players) = row["players"].as_array()
    {
        for (i, player) in players.iter().enumerate() {
            // STAT always has four records. Empty lobby slots are zero-filled.
            if player["max_hp"] == 0 && player["max_mp"] == 0 && player.get("player_uid").is_none()
            {
                continue;
            }
            let name = player["player_name"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| format!("Player {i}"));
            events.push(observation(
                player,
                "VITALS",
                format!("{name} · {}", summary::vitals(player)),
                format!("{prefix}players/{i}/hp"),
            ));
        }
        return result;
    }
    if tag == Opcode::BNTY
        && let Some(targets) = row["target_uids"].as_array()
    {
        for (i, target) in targets.iter().filter_map(Value::as_u64).enumerate() {
            let source = EventTracker::source();
            if !(source.is_id)("target_uids", target) {
                continue;
            }
            let mut event = Activity {
                kind: "BOUNTY",
                text: format!("{} · bounty on #{target}", summary::player(row)),
                path: format!("{prefix}target_uids/{i}"),
                ..Default::default()
            };
            event.participant(target, None);
            if let Some(id) = row["player_uid"].as_u64() {
                event.participant(id, Some("Player"));
            }
            events.push(event);
        }
        if !events.is_empty() {
            return result;
        }
    }
    if tag == Opcode::ENSM
        && let Some(entries) = row["ensemble_updates"].as_array()
    {
        for (i, entry) in entries.iter().enumerate() {
            events.push(observation(
                entry,
                "MUSIC",
                format!("{} · ensemble update", summary::player(entry)),
                format!("{prefix}ensemble_updates/{i}/encoded"),
            ));
        }
        return result;
    }

    if tag == Opcode::ENTU {
        result.traffic = Some("entity updates");
    }
    let (kind, field, mut text) = summary::describe(tag, row, outgoing, meaning);
    if row["event"]["confidence"] == "inferred" {
        text.push_str(" (inferred)");
    }
    let mut path = format!("{prefix}{field}");
    if !packet.metadata.offsets_info.contains_key(&path) {
        // Select a real field of the inner message, never a SAFE sequence.
        path = packet
            .metadata
            .offsets_info
            .iter()
            .filter(|(key, range)| key.starts_with(prefix) && range.size > 0)
            .min_by_key(|(key, range)| (range.offset, *key))
            .map(|(key, _)| key.clone())
            .unwrap_or_else(|| format!("{prefix}opcode_meaning"));
    }
    events.push(observation(row, kind, text, path));
    result
}

fn observation(row: &Value, kind: &'static str, text: String, path: String) -> Activity {
    let mut event = Activity {
        kind,
        text,
        path,
        transition: match kind {
            "APPEARED" | "SUMMON" | "WALL_CREATED" => ActivityTransition::Appeared,
            "REMOVED" => ActivityTransition::LeftView,
            "DIED" | "DESTROYED" | "WALL_DESTROYED" => ActivityTransition::Destroyed,
            _ => ActivityTransition::Other,
        },
        objects: EventTracker::source().references(row),
        ..Default::default()
    };
    let subject = row["uid"]
        .as_u64()
        .or_else(|| row["vendor_uid"].as_u64())
        .or_else(|| row["wall_id"].as_u64())
        .or_else(|| row["player_uid"].as_u64())
        .or_else(|| row["event"]["object_uid"].as_u64());
    if let Some(station) = row["station_uid"].as_u64() {
        event.participant(station, Some("GameObject"));
    }
    if let Some(actor) = row["interacting_uid"].as_u64() {
        event.participant(actor, Some("Player"));
    }
    if let Some(leader) = row["leader_uid"].as_u64() {
        event.participant(leader, Some("Player"));
    }
    if let Some(id) = subject.filter(|id| event.objects.contains(id)) {
        event.participant(id, events::type_label(&row["object_type"]));
        // Keep individual actions (e.g. open/close) distinct from periodic
        // samples. A group can be expanded to the original datagrams.
        if matches!(
            kind,
            "MOVEMENT"
                | "ENTITY"
                | "VITALS"
                | "EFFECTS"
                | "HEALTH"
                | "MANA"
                | "HUNGER"
                | "FLAG"
                | "STAT_FLAG"
                | "APPEARANCE"
                | "SKILL"
                | "BODY_PART"
                | "SOUND"
                | "MUSIC"
                | "PARTICLE"
                | "STOCK"
                | "ITEM_UPDATE"
                | "FOLLOWER"
                | "ATTRIBUTES"
        ) {
            event.group_by(kind, id, summary::subject(row, id), summary::position(row));
        }
    }
    event
}

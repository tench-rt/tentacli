//! Interpret facts recorded at decode time, even when the viewer is behind live play.
use serde_json::Value;

use crate::client::{Activity, ActivityTransition, Packet, PacketActivity, PacketType};

use super::world::WORLD;

fn transition(kind: &str) -> ActivityTransition {
    match kind {
        "APPEARED" | "PLAYER_JOINED" | "RESPAWNED" | "ITEM_APPEARED" | "ITEM_RESPAWN"
        | "TELEPORT_IN" => ActivityTransition::Appeared,
        "LEFT_VIEW" | "ITEM_LEFT_VIEW" | "PLAYER_LEFT" | "TELEPORT_OUT" => {
            ActivityTransition::LeftView
        }
        "OBITUARY" | "DIED" | "ITEM_POP" => ActivityTransition::Destroyed,
        _ => ActivityTransition::Other,
    }
}

// Entity slots can be reused. Classify the participants while the original
// snapshot is available, even when a pickup has no unambiguous item ID.
fn object_types(event: &str, subject: &str) -> &'static [&'static str] {
    match (event, subject) {
        ("ITEM_PICKUP", _) => &["Player", "Item"],
        ("GLOBAL_ITEM_PICKUP", _) | (_, "Item") => &["Item"],
        ("MISSILE_HIT", _) => &["Missile", "Player"],
        (
            "OBITUARY" | "BULLET_HIT" | "TELEPORT_IN" | "TELEPORT_OUT" | "FIRE_WEAPON" | "MOVEMENT"
            | "PAIN" | "JUMP_PAD",
            "Event",
        ) => &["Event", "Player"],
        (_, "Missile") => &["Missile", "Player"],
        (_, "Grapple") => &["Grapple", "Player"],
        (_, "Corpse") => &["Corpse", "Player"],
        (_, "Mover") => &["Mover"],
        (_, "PushTrigger") => &["PushTrigger"],
        (_, "TeleportTrigger") => &["TeleportTrigger"],
        (_, "Portal") => &["Portal"],
        (_, "Camera") => &["Camera"],
        (_, "Beam") => &["Beam"],
        (_, "Speaker") => &["Speaker"],
        (_, "Team") => &["Team"],
        (_, "Event") => &["Event"],
        _ => &["Player"],
    }
}

pub fn collect(packet: &Packet) -> PacketActivity {
    let mut result = PacketActivity::default();
    let name = packet.metadata.packet_name.as_str();
    if packet.metadata.packet_type == PacketType::Outgoing {
        if matches!(name, "CLC_MOVE" | "CLC_MOVE_NO_DELTA") {
            result.traffic = Some("idle moves");
        }
        return result;
    }
    if !matches!(
        name,
        "SVC_GAMESTATE" | "SVC_SERVER_COMMAND" | "SVC_SNAPSHOT" | "SVC_DOWNLOAD"
    ) {
        return result;
    }
    let Ok(data) = serde_json::from_str::<Value>(&packet.content.json) else {
        return result;
    };
    let events = &mut result.events;
    for (i, row) in data["gamestate"]["configstrings"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        if let Some(map) = row["map"].as_str().filter(|s| !s.is_empty()) {
            events.push(Activity {
                kind: "MAP",
                transition: ActivityTransition::Other,
                text: map.into(),
                path: format!("gamestate/configstrings/{i}/map"),
                details: &[
                    ("Mode", "game_type"),
                    ("Max players", "max_clients"),
                    ("Frag limit", "frag_limit"),
                    ("Minutes", "time_limit_minutes"),
                ],
                objects: vec![],
                object_types: Default::default(),
                ..Default::default()
            });
        }
    }
    for (i, row) in data["commands"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        if row["repeated"] == true {
            continue;
        }
        let config = &row["config"];
        let (kind, text, field) = match row["command"].as_str() {
            Some("chat") => ("CHAT", &row["message"], "message"),
            Some("tchat") => ("TEAM_CHAT", &row["message"], "message"),
            Some("map_restart") => ("MAP_RESTART", &Value::Null, "command"),
            _ if row["player_change"] == "PLAYER_JOINED" => {
                ("PLAYER_JOINED", &config["name"], "config/name")
            }
            _ if row["player_change"] == "PLAYER_LEFT" => {
                ("PLAYER_LEFT", &row["previous_name"], "config/index")
            }
            _ => continue,
        };
        let path = format!("commands/{i}/{field}");
        events.push(Activity {
            kind,
            transition: transition(kind),
            text: text.as_str().unwrap_or_default().into(),
            path: if packet.field_bits(&path).is_some() {
                path
            } else {
                format!("commands/{i}/text")
            },
            details: &[],
            objects: config["client_id"].as_u64().into_iter().collect(),
            object_types: std::borrow::Cow::Borrowed(if config["client_id"].is_number() {
                &["Player"]
            } else {
                &[]
            }),
            ..Default::default()
        });
    }
    let frame = &data["snapshot"];
    if frame.is_object() {
        result.traffic = Some("snapshots");
        if frame["missing_base"] == true || frame["active"] == false {
            return result;
        }
        observe(events, "snapshot/player", &frame["player"]);
        let entities = frame["entities"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        for (i, row) in entities.iter().enumerate() {
            observe(events, &format!("snapshot/entities/{i}"), row);
        }
        // EF_DEAD and the temporary obituary often arrive together. Prefer
        // the obituary, which also names the killer and cause of death.
        events.retain(|event| {
            let related = match event.kind {
                "DIED" => "victim_id",
                "ITEM_LEFT_VIEW" => "matched_item_id",
                _ => return true,
            };
            !entities.iter().any(|row| {
                row["event_repeated"] != true
                    && row[related]
                        .as_u64()
                        .is_some_and(|id| event.objects.contains(&id))
            })
        });
    }
    result
}

fn shot(name: &str, weapon: &str, ammo: &Value) -> String {
    let mut text = format!("{name} · {weapon}");
    if let Some(count) = ammo.as_u64() {
        text.push_str(&format!(" ({count} left)"));
    } else if ammo == "UNLIMITED" {
        text.push_str(" (unlimited)");
    }
    text
}

fn observe(events: &mut Vec<Activity>, path: &str, row: &Value) {
    let name = row["name"].as_str().unwrap_or_default();
    let kind = row["object_type"].as_str().unwrap_or_default();
    let activity = |kind, text, key: &str, others: &[&str]| {
        let objects = std::iter::once("entity_id")
            .chain(others.iter().copied())
            .filter_map(|field| row[field].as_u64())
            .filter(|&id| id < u64::from(WORLD))
            .collect();
        Activity {
            kind,
            transition: transition(kind),
            text,
            path: format!("{path}/{key}"),
            details: &[
                ("Name", "name"),
                ("Entity", "entity_id"),
                ("Type", "object_type"),
                ("Weapon", "weapon"),
                ("Item", "item_name"),
                ("Movement", "movement"),
                ("Ground", "ground"),
                ("Health", "health"),
                ("Armor", "armor"),
                ("Ammo at snapshot", "ammo_left"),
                ("Effects", "effects"),
                ("Description", "description"),
                ("Pickup", "item_description"),
                ("Item type", "item_type"),
                ("Map count", "map_count"),
                ("Dropped", "dropped"),
                ("Shooter", "shooter_name"),
                ("Sound", "sound_name"),
                ("Team", "team"),
                ("Actor", "actor_id"),
                ("Actor name", "actor_name"),
                ("Victim", "victim_id"),
                ("Victim name", "victim_name"),
                ("Killer", "killer_id"),
                ("Killer name", "killer_name"),
                ("Target", "target_name"),
                ("Matched item", "matched_item_id"),
                ("Camera", "camera_id"),
                ("Portal", "portal_id"),
                ("Position", "location"),
                ("Center", "map_center"),
                ("Targets", "targets"),
                ("Triggered by", "triggered_by"),
                ("Trigger", "trigger_name"),
                ("Trigger ID", "trigger_id"),
                ("Matched by", "trigger_match"),
                ("Activations", "activation_count"),
            ],
            objects,
            object_types: object_types(kind, row["object_type"].as_str().unwrap_or_default())
                .into(),
            ..Default::default()
        }
    };
    let mut add = |kind, text, key: &str, others: &[&str]| {
        let mut entry = activity(kind, text, key, others);
        if matches!(kind, "TELEPORT_OUT" | "JUMP_PAD")
            && let Some(id) = row["trigger_id"].as_u64()
            && let Some(name) = row["trigger_name"].as_str()
        {
            let trigger = if kind == "TELEPORT_OUT" {
                "TeleportTrigger"
            } else {
                "PushTrigger"
            };
            entry.participant(id, Some(trigger));
            let inferred = if row["trigger_match"] == "map bounds" {
                " (inferred)"
            } else {
                ""
            };
            entry.text.push_str(&format!(" · {name}{inferred}"));
        }
        let subject = match kind {
            // Temporary events carry the player's slot separately. Events
            // attached to the player entity can omit the actor field.
            "MOVEMENT" | "FIRE_WEAPON" | "PAIN"
                if others.contains(&"actor_id")
                    && (row["actor_id"].is_number() || row["object_type"] == "Event") =>
            {
                Some(("actor_id", "actor_name"))
            }
            "MOVEMENT" | "FIRE_WEAPON" | "PAIN" | "EFFECTS" => Some(("entity_id", "name")),
            "BULLET_HIT" | "MISSILE_HIT" => Some(("target_id", "target_name")),
            _ => None,
        };
        if let Some((id_field, name_field)) = subject
            && let Some(id) = row[id_field]
                .as_u64()
                .filter(|id| entry.objects.contains(id))
        {
            // Snapshot deltas can omit coordinates. Do not invent a zero axis.
            let position = match (row["x"].as_f64(), row["y"].as_f64(), row["z"].as_f64()) {
                (Some(x), Some(y), Some(z)) if kind == "MOVEMENT" && id_field == "entity_id" => {
                    Some(format!("({x:.1}, {y:.1}, {z:.1})"))
                }
                _ => None,
            };
            let name = row[name_field].as_str().unwrap_or_default();
            entry.group_by(kind, id, name.into(), position);
        }
        events.push(entry);
    };

    if kind == "Item" {
        let item = format!("{name} #{}", row["entity_id"]);
        if row["event_repeated"] != true && row["event"] == "ITEM_RESPAWN" {
            add("ITEM_RESPAWN", item, "event", &[]);
        } else if row["event_repeated"] != true && row["event"] == "ITEM_POP" {
            add("ITEM_POP", item, "event", &[]);
        } else if row["visibility"] == "ENTERED_VIEW" {
            add("ITEM_APPEARED", item, "entity_id", &[]);
        } else if row["visibility"] == "LEFT_VIEW" {
            add("ITEM_LEFT_VIEW", item, "entity_id", &[]);
        }
        return;
    }
    if matches!(
        kind,
        "Player"
            | "Missile"
            | "Corpse"
            | "Mover"
            | "PushTrigger"
            | "TeleportTrigger"
            | "Beam"
            | "Portal"
            | "Camera"
            | "Speaker"
            | "Grapple"
            | "Team"
    ) {
        let related: &[&str] = match kind {
            "Corpse" => &["client_id"],
            "Camera" => &["portal_id"],
            "Portal" => &["camera_id"],
            "Missile" | "Grapple" => &["shooter_id"],
            _ => &[],
        };
        match row["visibility"].as_str() {
            Some("ENTERED_VIEW") => {
                add("APPEARED", format!("{kind} · {name}"), "entity_id", related)
            }
            Some("LEFT_VIEW") => add(
                "LEFT_VIEW",
                format!("{kind} · {name}"),
                "entity_id",
                related,
            ),
            _ => {}
        }
    }
    if row["change"] == "REMOVE" {
        return;
    }
    let activated = row["trigger_match"] == "motion";
    if let Some(motion) = row["motion_change"]
        .as_str()
        .or(activated.then_some("Active"))
    {
        let field = ["trajectory", "angular_trajectory", "x", "y", "z"]
            .into_iter()
            .find(|key| row.get(*key).is_some())
            .unwrap_or("entity_id");
        let kind = if activated { "ACTIVATED" } else { "MOVER" };
        add(kind, format!("{name} · {motion}"), field, &[]);
    }
    if let Some(camera) = row["camera_change"].as_str()
        && let Some(key) = ["movement_flags", "client_id", "movement_type"]
            .into_iter()
            .find(|k| row.get(*k).is_some())
    {
        let text = if camera == "FOLLOW" {
            format!("Following {name}")
        } else {
            "Free camera".into()
        };
        add("CAMERA", text, key, &[]);
    }
    if let Some(effects) = row["effects_change"].as_str()
        && let Some(key) = ["powerups", "powerup_until_ms"]
            .into_iter()
            .find(|k| row.get(*k).is_some())
    {
        let text = if effects == "NONE" {
            "Effects ended"
        } else {
            effects
        };
        add("EFFECTS", format!("{name} · {text}"), key, &[]);
    }
    if let Some(action) = row["movement_change"].as_str()
        && let Some(key) = [
            "legs_animation",
            "ground_entity_id",
            "velocity_z",
            "velocity_x",
            "velocity_y",
        ]
        .into_iter()
        .find(|k| row.get(*k).is_some())
    {
        add("MOVEMENT", format!("{name} · {action}"), key, &[]);
    }
    if let (Some(before), Some(after)) = (row["previous_weapon"].as_str(), row["weapon"].as_str()) {
        add(
            "WEAPON_CHANGE",
            format!("{name} · {before} → {after}"),
            "weapon",
            &[],
        );
    }
    if let Some(life) = row["life_change"].as_str()
        && row.get("flags").is_some()
    {
        add(
            if life == "DIED" { "DIED" } else { "RESPAWNED" },
            name.into(),
            "flags",
            &[],
        );
    }
    let weapon = row["weapon"].as_str().unwrap_or("Weapon");
    for event in row["new_events"].as_array().into_iter().flatten() {
        let Some(key) = event["source"].as_str() else {
            continue;
        };
        match event["event"].as_str() {
            Some("ITEM_PICKUP" | "GLOBAL_ITEM_PICKUP") => {
                let item = event["item_name"].as_str().unwrap_or("Unknown item");
                add("ITEM_PICKUP", format!("{name} · {item}"), key, &[]);
            }
            Some("JUMP_PAD") => add("JUMP_PAD", name.into(), key, &[]),
            Some("JUMP") if row["movement_change"] != "Jumping" => {
                add("MOVEMENT", format!("{name} · Jumping"), key, &[]);
            }
            Some("PAIN") => {
                add(
                    "PAIN",
                    format!("{name} · {} HP", event["remaining_health"]),
                    key,
                    &[],
                );
            }
            Some("FIRE_WEAPON") => {
                add(
                    "FIRE_WEAPON",
                    shot(name, weapon, &event["ammo_left"]),
                    key,
                    &[],
                );
            }
            _ => {}
        }
    }
    if row["event_repeated"] == true {
        return;
    }
    let (event, key) = if kind == "Event" {
        (
            name,
            if row.get("entity_type").is_some() {
                "entity_type"
            } else {
                "entity_id"
            },
        )
    } else {
        let Some(event) = row["event"].as_str() else {
            return;
        };
        (event, "event")
    };
    let actor = row["actor_name"].as_str().unwrap_or(name);
    match event {
        "ITEM_PICKUP" | "GLOBAL_ITEM_PICKUP" => {
            let item = row["item_name"].as_str().unwrap_or("Unknown item");
            if event == "GLOBAL_ITEM_PICKUP" {
                add("GLOBAL_ITEM_PICKUP", item.into(), key, &[]);
            } else {
                let mut text = format!("{actor} · {item}");
                if let Some(id) = row["matched_item_id"].as_u64() {
                    text.push_str(&format!(" #{id}"));
                }
                add("ITEM_PICKUP", text, key, &["actor_id", "matched_item_id"]);
            }
        }
        "TELEPORT_IN" | "TELEPORT_OUT" => {
            let effect = if event == "TELEPORT_IN" {
                "TELEPORT_IN"
            } else {
                "TELEPORT_OUT"
            };
            let text = if let Some(position) = row["location"].as_str() {
                format!("{actor} · {position}")
            } else {
                actor.into()
            };
            add(effect, text, key, &["actor_id"]);
        }
        "JUMP_PAD" => add("JUMP_PAD", actor.into(), key, &["actor_id"]),
        "JUMP" if row["movement_change"] != "Jumping" => {
            add("MOVEMENT", format!("{actor} · Jumping"), key, &["actor_id"]);
        }
        "PAIN" if row["remaining_health"].is_number() => {
            add(
                "PAIN",
                format!("{actor} · {} HP", row["remaining_health"]),
                key,
                &["actor_id"],
            );
        }
        "OBITUARY" => {
            let victim = row["victim_name"].as_str().unwrap_or("Unknown");
            let killer = row["killer_name"].as_str().unwrap_or("Unknown");
            let cause = row["means_of_death"].as_str().unwrap_or("Unknown");
            let death = format!("{victim} died · {cause}");
            if row["killer_id"] == row["victim_id"] || row["killer_id"] == WORLD {
                add("OBITUARY", death, key, &["victim_id"]);
            } else {
                // The victim's death is still observable without the attacker.
                let mut event = activity(
                    "OBITUARY",
                    format!("{killer} killed {victim} · {cause}"),
                    key,
                    &["victim_id", "killer_id"],
                );
                let mut fallback = activity("OBITUARY", death, key, &["victim_id"]);
                fallback.details = &[("Victim", "victim_id"), ("Cause", "means_of_death")];
                event.fallback = Some(Box::new(fallback));
                events.push(event);
            }
        }
        "FIRE_WEAPON" => add(
            "FIRE_WEAPON",
            shot(actor, weapon, &row["ammo_left"]),
            key,
            &["actor_id"],
        ),
        "BULLET_HIT_FLESH" => {
            let shooter = row["shooter_name"].as_str().unwrap_or("Unknown");
            let target = row["target_name"].as_str().unwrap_or("Unknown");
            add(
                "BULLET_HIT",
                format!("{shooter} → {target}"),
                key,
                &["shooter_id", "target_id"],
            );
        }
        "MISSILE_HIT" => {
            let target = row["target_name"].as_str().unwrap_or("Unknown");
            add(
                "MISSILE_HIT",
                format!("{weapon} → {target}"),
                key,
                &["target_id"],
            );
        }
        _ => {}
    }
}

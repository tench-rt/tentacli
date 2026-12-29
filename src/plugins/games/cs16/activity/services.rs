use super::*;

pub(super) fn collect(name: &str, item: &Record<'_>, out: &mut PacketActivity) {
    let row = item.row;
    let label = item.label();
    let event = match name {
        "SVC_SERVERINFO" => item.event("MAP", row["level"].as_str().unwrap_or_default(), "level"),
        "SVC_CLIENTDATA" => {
            let (Some(coords), Some(id)) = (position(row), row["object_id"].as_u64()) else {
                return;
            };
            let field = ["origin[0]", "origin[1]", "origin[2]"]
                .into_iter()
                .find(|key| row["fields"].get(*key).is_some())
                .map(|axis| format!("fields/{axis}"))
                .unwrap_or_else(|| "from".into());
            let mut movement = item.event("MOVEMENT", format!("{label} · {coords}"), &field);
            movement.group_by("MOVEMENT", id, label.into(), Some(coords));
            movement
        }
        "SVC_UPDATEUSERINFO" => {
            let Some(id) = row["object_id"].as_u64() else {
                return;
            };
            if row["left"] == true {
                let mut event = item.event("LEFT", label, "slot");
                event.transition = ActivityTransition::LeftView;
                event
            } else {
                if let (Some(previous), Some(name)) = (
                    row["previous_object_id"].as_u64(),
                    row["previous_name"].as_str(),
                ) {
                    let mut left = Activity {
                        kind: "LEFT",
                        text: name.into(),
                        transition: ActivityTransition::LeftView,
                        path: format!("{}/user_id", item.base),
                        ..Default::default()
                    };
                    left.participant(previous, Some("Player"));
                    if let Some(team) = row["previous_team_object_id"].as_u64() {
                        left.participant(team, Some("Team"));
                    }
                    out.events.push(left);
                }
                if row["unnamed"] != true {
                    out.identified = Some((id, label.into()));
                }
                let joined = row["joined"] == true;
                let mut event =
                    item.event(if joined { "JOINED" } else { "PLAYER" }, label, "userinfo");
                if joined {
                    event.transition = ActivityTransition::Appeared;
                }
                if row["unnamed"] == true {
                    event.awaiting_name = Some(id);
                }
                event
            }
        }
        "SVC_DISCONNECT" => item.event(
            "DISCONNECT",
            row["reason"].as_str().unwrap_or_default(),
            "reason",
        ),
        "SVC_SETPAUSE" => item.event(
            "PAUSE",
            if row["paused"] == 0 {
                "Resumed"
            } else {
                "Paused"
            },
            "paused",
        ),
        "SVC_CENTERPRINT" | "SVC_CUTSCENE" | "SVC_FINALE" => {
            item.event("MESSAGE", row["text"].as_str().unwrap_or_default(), "text")
        }
        "SVC_INTERMISSION" => item.event("ROUND", "Intermission", ""),
        "SVC_EVENT" => {
            for (i, event) in row["events"].as_array().into_iter().flatten().enumerate() {
                let path = format!("{}/events/{i}", item.base);
                let entry = Record {
                    packet: item.packet,
                    base: &path,
                    row: event,
                };
                out.events.push(script(&entry));
            }
            return;
        }
        "SVC_EVENT_RELIABLE" => script(item),
        "SVC_SOUND" | "SVC_SPAWNSTATICSOUND" => {
            if let Some(phrase) = row["sound"]
                .as_str()
                .and_then(super::super::rounds::radio_phrase)
            {
                out.events.push(item.radio(phrase, "sample"));
                return;
            }
            let sound = row["sound"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| format!("Sample {}", row["sample"]));
            let mut event = item.detail("SOUND", format!("{label} · {sound}"), "sample");
            event.object_only = true;
            event
        }
        "SVC_STOPSOUND" => item.detail(
            "SOUND",
            format!("{label} · stop channel {}", row["channel"]),
            "channel",
        ),
        "SVC_TEMP_ENTITY" | "SVC_DIRECTOR" if row["text"].is_string() => {
            out.events.extend(item.hud());
            return;
        }
        "SVC_DIRECTOR" if row["primary_object_id"].is_number() => item.detail(
            "DIRECTOR",
            format!(
                "Camera subjects {} and {}",
                row["primary_id"], row["secondary_id"]
            ),
            "primary_id",
        ),
        "SVC_TEMP_ENTITY" => {
            let mut event = item.event(
                "EFFECT",
                format!("Temporary effect {}", row["effect"]),
                "effect",
            );
            event.group_by(
                "EFFECT",
                row["object_id"].as_u64().unwrap_or(0),
                format!("Effect {}", row["effect"]),
                None,
            );
            event
        }
        "SVC_PARTICLE" => item.event("EFFECT", format!("{} particles", row["count"]), "count"),
        "SVC_VOICEDATA" => item.detail("VOICE", format!("{label} · voice"), "slot"),
        "SVC_WEAPONANIM" => item.event(
            "WEAPON",
            format!("Animation {}", row["sequence"]),
            "sequence",
        ),
        "SVC_SETVIEW" => item.detail(
            "VIEW",
            format!("Camera target {}", row["entity_id"]),
            "entity_id",
        ),
        "SVC_SETANGLE" | "SVC_ADDANGLE" | "SVC_CROSSHAIRANGLE" => {
            item.event("VIEW", "View rotation", "yaw")
        }
        "SVC_TIMESCALE" => item.event("TIME SCALE", format!("{}×", row["factor"]), "factor"),
        // Clock samples, pings, transport, resource tables, cosmetics and
        // engine settings are available in Packets without a gameplay event.
        _ => return,
    };
    out.events.push(event);
}

fn script(item: &Record<'_>) -> Activity {
    let name = item.row["script"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| format!("Event {}", item.row["index"]));
    let mut event = item.event("EVENT", format!("{} · {name}", item.label()), "index");
    if let Some(&id) = event.objects.first() {
        event.group_by("EVENT", id, item.label().into(), None);
    }
    event
}

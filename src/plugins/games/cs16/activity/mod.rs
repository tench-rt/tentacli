//! Activity reads the command-local observations, never a newer live world.
mod entities;
mod game;
mod services;

use crate::client::prelude::*;
use serde_json::Value;

// Activity holds static type names. Only accept labels the observer
// produces, never intern arbitrary text from a server packet.
const OBJECT_TYPES: &[&str] = &[
    "Player",
    "Team",
    "Objective",
    "Entity",
    "Item",
    "Grenade",
    "Bomb",
    "Animal",
    "Hostage",
    "Vehicle",
    "Platform",
    "Door",
    "Button",
    "Breakable",
    "Structure",
    "Sprite",
    "Model",
];

pub(super) fn collect(packet: &Packet) -> PacketActivity {
    let mut out = PacketActivity::default();
    if packet.metadata.packet_type != PacketType::Incoming
        || matches!(packet.metadata.opcode, PacketOpcode::Text(_))
    {
        return out;
    }
    let Ok(data) = serde_json::from_str::<Value>(&packet.content.json) else {
        return out;
    };
    let Some(commands) = data["commands"].as_array() else {
        return out;
    };
    for (index, cmd) in commands.iter().enumerate() {
        let Some((name, row)) = cmd.as_object().and_then(|o| o.iter().next()) else {
            continue;
        };
        if row.get("decode_error").is_some() || row["hidden"] == true || row["unchanged"] == true {
            continue;
        }
        let base = format!("commands/{index}/{name}");
        let record = Record {
            packet,
            base: &base,
            row,
        };
        // A stock radio call sends the sound first and the matching
        // caption immediately after it. Prefer the richer caption, but
        // never collapse two calls from different players or datagrams.
        if name == super::opcodes::UserMessage::SEND_AUDIO
            && row["radio"].is_string()
            && let Some(text) = commands
                .get(index + 1)
                .and_then(|next| next.get(super::opcodes::UserMessage::TEXT_MSG))
            && row["object_id"].is_number()
            && row["object_id"] == text["object_id"]
            && row["radio"] == text["radio"]
        {
            continue;
        }
        match name.as_str() {
            "SVC_PACKETENTITIES" | "SVC_DELTAPACKETENTITIES" => {
                entities::snapshot(&record, &mut out)
            }
            name if name.starts_with("SVC_") => services::collect(name, &record, &mut out),
            name => game::collect(name, &record, &mut out),
        }
    }
    out
}

struct Record<'a> {
    packet: &'a Packet,
    base: &'a str,
    row: &'a Value,
}

impl Record<'_> {
    fn radio(&self, phrase: &str, field: &str) -> Activity {
        let mut text = phrase.to_owned();
        if let Some(sender) = self.row["name"].as_str().filter(|s| !s.is_empty()) {
            text.push_str(&format!(" — {sender}"));
        }
        if let Some(place) = self.row["location"].as_str().filter(|s| !s.is_empty()) {
            text.push_str(&format!(" · {place}"));
        }
        let mut event = self.event("RADIO", text, field);
        event.details = &[
            ("Sender", "name"),
            ("Location", "location"),
            ("Call", "radio"),
        ];
        event
    }

    // Keep an on-screen line as evidence, without assuming that it
    // belongs to the player being followed by the spectator camera.
    fn hud(&self) -> Option<Activity> {
        let text = self.row["text"]
            .as_str()?
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if text.is_empty() {
            return None;
        }
        let mut event = self.event("HUD", &text, "text");
        event.group_by("HUD", 0, text, None);
        Some(event)
    }

    fn event(&self, kind: &'static str, text: impl Into<String>, field: &str) -> Activity {
        let path = format!("{}/{field}", self.base);
        let mut event = Activity {
            kind,
            text: text.into(),
            // Empty messages (e.g. BombPickup) have no bytes to highlight.
            // Never anchor them on another command in the same datagram.
            path: if self.packet.field_bits(&path).is_some() {
                path
            } else {
                self.base.to_owned()
            },
            ..Default::default()
        };
        for (key, kind) in [
            ("object_id", "kind"),
            ("killer_object_id", "killer_kind"),
            ("victim_object_id", "victim_kind"),
            ("assistant_object_id", "assistant_kind"),
            ("team_object_id", "team_kind"),
            ("killer_team_object_id", "killer_team_kind"),
            ("victim_team_object_id", "victim_team_kind"),
            ("bomb_object_id", "bomb_kind"),
            ("hostage_object_id", "hostage_kind"),
            ("primary_object_id", "primary_kind"),
            ("secondary_object_id", "secondary_kind"),
        ] {
            if let Some(id) = self.row[key].as_u64() {
                let kind = self.row[kind]
                    .as_str()
                    .and_then(|label| OBJECT_TYPES.iter().copied().find(|&value| value == label));
                event.participant(id, kind);
            }
        }
        // A direct slot replacement emits a separate LEFT event for the
        // former occupant. The new player's JOINED has no team yet.
        if self.row["previous_object_id"].is_null()
            && let Some(id) = self.row["previous_team_object_id"].as_u64()
        {
            event.participant(id, Some("Team"));
        }
        event
    }

    fn detail(&self, kind: &'static str, text: impl Into<String>, field: &str) -> Activity {
        let mut event = self.event(kind, text, field);
        if let Some(&id) = event.objects.first() {
            event.group_by(kind, id, self.label().into(), position(self.row));
            event.object_only = true;
        }
        event
    }

    fn label(&self) -> &str {
        self.row["name"]
            .as_str()
            .filter(|v| !v.is_empty())
            .or_else(|| self.row["team"].as_str())
            .unwrap_or("World")
    }

    fn first_field(&self) -> &str {
        self.row
            .as_object()
            .and_then(|o| {
                o.keys().find(|k| {
                    self.packet
                        .field_bits(&format!("{}/{k}", self.base))
                        .is_some()
                })
            })
            .map_or("", String::as_str)
    }
}

fn position(row: &Value) -> Option<String> {
    let p = row["position"].as_array()?;
    Some(format!(
        "({:.1}, {:.1}, {:.1})",
        p.first()?.as_f64()?,
        p.get(1)?.as_f64()?,
        p.get(2)?.as_f64()?
    ))
}

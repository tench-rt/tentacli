//! Player summaries use reconstructed state, never just the changed delta fields.
use serde_json::Value;

use super::labels;
use super::world::{Fields, GameState, Snapshot};

pub fn movement(fields: &Fields) -> &'static str {
    if fields.get("dead") == Some(&Value::Bool(true)) {
        return "Dead";
    }
    let animation = fields.get("legs_animation").and_then(Value::as_str);
    if animation == Some("LEGS_SWIM") {
        return "Swimming";
    }
    let jumping = matches!(animation, Some("LEGS_JUMP" | "LEGS_JUMPB"));
    if fields.get("ground_entity_id").is_some_and(|id| id == "AIR") {
        // PM_GroundTraceMissed also plays the jump animation off a ledge.
        if fields
            .get("velocity_z")
            .and_then(Value::as_f64)
            .is_some_and(|z| z < 0.0)
        {
            return "Falling";
        }
        return if jumping { "Jumping" } else { "Airborne" };
    }
    // PM_Footsteps distinguishes walking, running and crouching by input.
    // Speed alone cannot tell a slow run from a deliberate walk.
    match animation {
        Some("LEGS_WALKCR" | "LEGS_BACKCR") => "Crouch walking",
        Some("LEGS_IDLECR") => "Crouching",
        Some("LEGS_WALK" | "LEGS_BACKWALK") => "Walking",
        Some("LEGS_RUN" | "LEGS_BACK") => "Running",
        Some("LEGS_JUMP" | "LEGS_JUMPB") => "Jumping",
        Some("LEGS_LAND" | "LEGS_LANDB") => "Landing",
        Some("LEGS_IDLE" | "LEGS_TURN") => "Standing",
        _ => {
            if ["velocity_x", "velocity_y", "velocity_z"]
                .iter()
                .any(|key| {
                    fields
                        .get(*key)
                        .and_then(Value::as_f64)
                        .is_some_and(|v| v != 0.0)
                })
            {
                "Moving"
            } else {
                "Standing"
            }
        }
    }
}

pub fn ground(id: &Value, game: &GameState, frame: &Snapshot) -> String {
    // ENTITYNUM_WORLD is static map geometry. A regular ID can be a lift,
    // a moving platform or another player supporting this one.
    match id.as_str() {
        Some("WORLD") => "Map geometry".into(),
        Some("AIR") => "No ground contact".into(),
        _ => {
            let Some(slot) = id.as_u64().and_then(|n| u16::try_from(n).ok()) else {
                return "Unknown".into();
            };
            if let Some(fields) = frame.entities.get(&slot) {
                let (_, name) = game.describe(slot, fields, false);
                if name.ends_with(&format!(" #{slot}")) {
                    name
                } else {
                    format!("{name} (#{slot})")
                }
            } else {
                format!("Entity #{slot}")
            }
        }
    }
}

pub fn effects(fields: &Fields) -> String {
    if let Some(bits) = fields.get("powerups").and_then(Value::as_u64) {
        return labels::mask_names(bits as u32, labels::POWERUPS);
    }
    // playerState keeps absolute expiry times. Persistent effects can be
    // refreshed every frame, so compare active slots, not the timestamps.
    let active = fields
        .get("powerup_until_ms")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter(|(_, until)| until.as_i64().is_some_and(|t| t != 0))
        .map(|(key, _)| key.to_ascii_uppercase())
        .collect::<Vec<_>>();
    if active.is_empty() {
        "NONE".into()
    } else {
        active.join(" | ")
    }
}

pub fn summary(row: &mut Value, fields: &Fields, player_state: bool) {
    row["movement"] = movement(fields).into();
    if let Some(weapon) = fields.get("weapon") {
        row["weapon"] = weapon.clone();
    }
    if player_state {
        // Only playerState includes these arrays. Unchanged slots in a full
        // snapshot use the zero baseline, including empty magazines and armor.
        for key in ["health", "armor"] {
            row[key] = fields
                .get("stats")
                .and_then(|stats| stats.get(key))
                .cloned()
                .unwrap_or(0.into());
        }
        if let Some(weapon) = fields
            .get("weapon")
            .and_then(Value::as_str)
            .filter(|s| *s != "NONE")
        {
            let slot = weapon.to_ascii_lowercase();
            let ammo = fields
                .get("ammo")
                .and_then(|a| a.get(&slot))
                .cloned()
                .unwrap_or(0.into());
            // PM_Weapon does not decrement amounts of 999 or more.
            row["ammo_left"] = if ammo.as_i64().is_some_and(|n| n >= 999) {
                "UNLIMITED".into()
            } else {
                ammo
            };
        }
    }
    row["effects"] = effects(fields).into();
}

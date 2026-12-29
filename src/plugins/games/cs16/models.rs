//! Counter-Strike display names for GoldSrc's per-map precache. Keep
//! the original model and engine fields available on each object card.
use super::goldsrc::{
    bsp::{self, Brush},
    state::{Fields, ModelLabel, State},
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;

pub(super) async fn resolve(state: &mut State) {
    let (level, crc) = (state.level.clone(), state.map_crc);
    let mut brushes = if state.models.values().any(|name| name.starts_with('*')) {
        tokio::task::spawn_blocking(move || bsp::load(&level, crc))
            .await
            .unwrap_or_default()
    } else {
        HashMap::new()
    };
    state.labels = Arc::new(
        state
            .models
            .iter()
            .map(|(&index, path)| {
                let brush = path
                    .strip_prefix('*')
                    .and_then(|n| n.parse::<u16>().ok())
                    .and_then(|number| brushes.remove(&number));
                (index, describe(path, brush))
            })
            .collect(),
    );
}

fn describe(path: &str, brush: Option<Brush>) -> ModelLabel {
    let normalized = path.replace('\\', "/").to_ascii_lowercase();
    let (kind, name) = if let Some(brush) = &brush {
        // func_tracktrain is a rail-guided mover. A func_vehicle can be
        // steered. Neither the controls nor the path nodes are vehicles.
        let (kind, label) = match brush.class.as_str() {
            "func_vehicle" => ("Vehicle", "Drivable vehicle"),
            "func_tracktrain" => ("Vehicle", "Track train"),
            "func_vehiclecontrols" => ("Structure", "Vehicle controls"),
            "func_tracktraincontrols" => ("Structure", "Train controls"),
            "func_train" => ("Platform", "Moving platform"),
            "func_plat" | "func_platrot" => ("Platform", "Lift"),
            "func_door" => ("Door", "Sliding door"),
            "func_door_rotating" => ("Door", "Rotating door"),
            "func_button" | "func_rot_button" => ("Button", "Button"),
            "func_breakable" => ("Breakable", "Breakable surface"),
            "func_pushable" => ("Structure", "Pushable block"),
            "func_illusionary" => ("Structure", "Non-solid surface"),
            "func_wall" => ("Structure", "Wall"),
            "func_wall_toggle" => ("Structure", "Switchable wall"),
            "func_rotating" => ("Structure", "Rotating structure"),
            "func_water" => ("Structure", "Water"),
            "func_ladder" => ("Structure", "Ladder"),
            other => ("Structure", other),
        };
        (kind, format!("{label} {path}"))
    } else if path.starts_with('*') {
        ("Structure", format!("Map structure {path}"))
    } else if let Some((kind, name)) = stock_model(&normalized) {
        (kind, name.to_owned())
    } else {
        // Mods frequently reuse stock filenames in a different folder.
        // Preserve the basename and path rather than guessing an item.
        let file = path
            .rsplit(['/', '\\'])
            .find(|s| !s.is_empty())
            .unwrap_or(path);
        if normalized.ends_with(".spr") {
            ("Sprite", file.to_owned())
        } else if normalized.ends_with(".bsp") {
            ("Structure", file.to_owned())
        } else {
            ("Model", file.to_owned())
        }
    };
    // CHostage::Precache falls back to scientist.mdl on cs_italy.
    // CHostage::Spawn uses MOVETYPE_STEP and SOLID_SLIDEBOX. Do not
    // promote static scenery using that same model to a hostage.
    ModelLabel {
        kind,
        name,
        brush,
        physics: (normalized == "models/scientist.mdl").then_some((4, 3)),
        status: match (kind, normalized.as_str()) {
            ("Item", _) => pickup_status,
            ("Grenade", _) => |state, fields| {
                // CGrenade::Spawn selects MOVETYPE_BOUNCE even after
                // the grenade has landed. It can still be waiting to explode.
                if physics(fields).0 == Some(10) {
                    Some("Thrown")
                } else {
                    pickup_status(state, fields)
                }
            },
            ("Bomb", "models/w_backpack.mdl") => {
                |_, fields| (physics(fields) == (Some(6), Some(1))).then_some("Dropped")
            }
            ("Bomb", "models/w_c4.mdl") => {
                |_, fields| (physics(fields) == (Some(6), Some(2))).then_some("Planted")
            }
            _ => |_, _| None,
        },
    }
}

fn physics(fields: &Fields) -> (Option<u64>, Option<u64>) {
    (
        fields.get("movetype").and_then(Value::as_u64),
        fields.get("solid").and_then(Value::as_u64),
    )
}

// CWeaponBox::Spawn and CArmoury::Spawn both use MOVETYPE_TOSS and
// SOLID_TRIGGER. CreateWeaponBox also links the player who dropped the
// weapon. CWeaponBox::Touch tests FL_ONGROUND server-side. The stock
// entity_state_t delta does not tell HLTV whether the weapon has landed.
fn pickup_status(state: &State, fields: &Fields) -> Option<&'static str> {
    if physics(fields) != (Some(6), Some(1)) {
        return None;
    }
    Some(if state.owner_slot(fields).is_some() {
        "Dropped"
    } else {
        "On the map"
    })
}

// AddToFullPack transmits the visible third-person weapon model. The
// stock p_ and w_ files share weapon names. A custom file remains visible
// by its path without inventing a weapon or an inventory for the player.
pub(super) fn held_weapon(path: &str) -> Option<&'static str> {
    let normalized = path.replace('\\', "/").to_ascii_lowercase();
    let weapon = normalized.strip_prefix("models/p_")?;
    if weapon == "c4.mdl" {
        return Some("C4");
    }
    let (kind, name) = stock_model(&format!("models/w_{weapon}"))?;
    matches!(kind, "Item" | "Grenade").then_some(name)
}

// ReGameDLL_CS player.cpp GetCSModelName maps weapons to world models.
// CGrenade::ShootSatchelCharge uses w_c4 instead of the dropped backpack.
// The two model paths describe what the client sees, not the round outcome.
fn stock_model(path: &str) -> Option<(&'static str, &'static str)> {
    let model = path.strip_prefix("models/")?.strip_suffix(".mdl")?;
    Some(match model {
        "chick" => ("Animal", "Chicken"),
        "hostage" | "hostagea" | "hostageb" | "hostagec" | "hostaged" | "scientist" => {
            ("Hostage", "Hostage")
        }
        "w_backpack" => ("Bomb", "C4 backpack"),
        "w_c4" => ("Bomb", "C4 charge"),
        "w_hegrenade" => ("Grenade", "HE grenade"),
        "w_smokegrenade" => ("Grenade", "Smoke grenade"),
        "w_flashbang" => ("Grenade", "Flashbang"),
        "w_thighpack" => ("Item", "Defuse kit"),
        "w_kevlar" => ("Item", "Kevlar vest"),
        "w_assault" => ("Item", "Kevlar and helmet"),
        "w_ak47" => ("Item", "AK-47"),
        "w_aug" => ("Item", "AUG"),
        "w_awp" => ("Item", "AWP"),
        "w_deagle" => ("Item", "Desert Eagle"),
        "w_elite" => ("Item", "Dual Berettas"),
        "w_famas" => ("Item", "FAMAS"),
        "w_fiveseven" => ("Item", "Five-SeveN"),
        "w_g3sg1" => ("Item", "G3SG1"),
        "w_galil" => ("Item", "Galil"),
        "w_glock18" => ("Item", "Glock-18"),
        "w_knife" => ("Item", "Knife"),
        "w_m249" => ("Item", "M249"),
        "w_m3" => ("Item", "M3"),
        "w_m4a1" => ("Item", "M4A1"),
        "w_mac10" => ("Item", "MAC-10"),
        "w_mp5" => ("Item", "MP5"),
        "w_p228" => ("Item", "P228"),
        "w_p90" => ("Item", "P90"),
        "w_scout" => ("Item", "Scout"),
        "w_sg550" => ("Item", "SG 550"),
        "w_sg552" => ("Item", "SG 552"),
        "w_shield" => ("Item", "Tactical shield"),
        "w_tmp" => ("Item", "TMP"),
        "w_ump45" => ("Item", "UMP45"),
        "w_usp" => ("Item", "USP"),
        "w_xm1014" => ("Item", "XM1014"),
        _ => return None,
    })
}

pub(super) fn properties(state: &State, fields: &Fields, owner_id: Option<u64>, card: &mut Value) {
    let (movement, solid) = physics(fields);
    let label = state.model_label(fields);
    if let Some(status) = label.and_then(|label| (label.status)(state, fields)) {
        card["status"] = json!(status);
    }
    // The engine can keep an owner slot on a dropped weapon. It does
    // not mean that the player is still carrying it.
    if let Some(slot) = state.owner_slot(fields) {
        card["source_slot"] = json!(slot);
        if owner_id == Some(state.id(slot))
            && state.players.contains_key(&slot)
            && !state.vacant.contains(&slot)
        {
            card["source_player"] = json!(state.name(slot));
        }
    }
    if let Some(brush) = label.and_then(|label| label.brush.as_ref()) {
        card["map_class"] = json!(brush.class);
        card["class_source"] = json!("Local BSP");
        if let Some(target) = &brush.target_name {
            card["target_name"] = json!(target);
        }
        if let Some(speed) = brush.speed {
            card["map_speed_units_per_second"] = json!(speed);
        }
    }
    // GoldSrc MOVETYPE_* and SOLID_* in common/const.h describe the
    // simulation rules. They don't say whether the entity is moving now.
    if let Some(mode) = movement {
        let name = match mode {
            0 => "Stationary",
            4 => "Walks under gravity",
            5 => "Flies without gravity",
            6 => "Affected by gravity",
            7 => "Pushes other objects",
            8 => "Passes through walls",
            9 => "Flying projectile",
            10 => "Can bounce",
            11 => "Bouncing projectile",
            12 => "Follows another entity",
            13 => "Collides with map geometry",
            _ => "",
        };
        if !name.is_empty() {
            card["physics"] = json!(name);
        }
    }
    if let Some(mode) = solid {
        let name = match mode {
            0 => "Non-solid",
            1 => "Detects touch",
            2 => "Bounding box",
            3 => "Sliding box",
            4 => "Uses map geometry",
            _ => "",
        };
        if !name.is_empty() {
            card["collision"] = json!(name);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_vehicle_classes_are_labeled_as_vehicles() {
        for (class, kind) in [
            ("func_vehicle", "Vehicle"),
            ("func_tracktrain", "Vehicle"),
            ("func_train", "Platform"),
            ("func_vehiclecontrols", "Structure"),
            ("func_tracktraincontrols", "Structure"),
        ] {
            let brush = Brush {
                class: class.into(),
                target_name: None,
                speed: Some(240.),
            };
            let label = describe("*23", Some(brush));
            assert_eq!(label.kind, kind);
            assert!(label.name.contains("*23"));
            let mut state = State::default();
            Arc::make_mut(&mut state.labels).insert(24, label);
            let fields = json!({"modelindex":24, "movetype":7});
            let mut card = json!({"object_type":kind});
            properties(&state, fields.as_object().unwrap(), None, &mut card);
            assert_eq!(card["map_class"], class);
            assert_eq!(card["class_source"], "Local BSP");
            assert_eq!(card["map_speed_units_per_second"], 240.);
        }
    }

    #[test]
    fn movement_and_collision_disambiguate_shared_world_models() {
        for (path, movement, solid, status) in [
            ("models/w_hegrenade.mdl", 10, 2, Some("Thrown")),
            ("models/w_hegrenade.mdl", 6, 1, Some("Dropped")),
            ("models/w_hegrenade.mdl", 0, 0, None),
            ("models/w_backpack.mdl", 6, 1, Some("Dropped")),
            ("models/w_c4.mdl", 6, 2, Some("Planted")),
            ("models/w_c4.mdl", 6, 1, None),
            ("models/zombie/w_hegrenade.mdl", 10, 2, None),
        ] {
            let mut state = State {
                max_clients: 16,
                ..Default::default()
            };
            Arc::make_mut(&mut state.models).insert(9, path.into());
            Arc::make_mut(&mut state.labels).insert(9, describe(path, None));
            Arc::make_mut(&mut state.players).entry(7).or_default().name = "Nova".into();
            let fields = json!({"modelindex":9, "movetype":movement, "solid":solid, "owner":7});
            let mut card = json!({});
            properties(
                &state,
                fields.as_object().unwrap(),
                Some(state.id(7)),
                &mut card,
            );
            assert_eq!(card["status"].as_str(), status, "{path}");
            assert_eq!(card["source_slot"], 7);
            assert_eq!(card["source_player"], "Nova");
            if let Some(status) = status {
                assert!(state.label(17, fields.as_object()).contains(status));
            }
        }
    }

    #[test]
    fn held_weapons_require_a_stock_player_model_path() {
        assert_eq!(held_weapon("models/p_usp.mdl"), Some("USP"));
        assert_eq!(held_weapon("models/p_c4.mdl"), Some("C4"));
        assert_eq!(held_weapon("models/p_flashbang.mdl"), Some("Flashbang"));
        assert_eq!(held_weapon("models/w_ak47.mdl"), None);
        assert_eq!(held_weapon("models/war3/p_ak47.mdl"), None);
    }
}

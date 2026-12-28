//! Stock OpenArena entity behavior, derived once from the BSP spawn keys.

use super::{Entity, Fields, name, origin};

fn flags(entity: &Entity) -> u32 {
    entity
        .get("spawnflags")
        .and_then(|s| s.parse().ok())
        .unwrap_or_default()
}

fn activation(details: &mut Fields, kind: &str) {
    details.insert("activation".into(), kind.into());
}

fn return_delay(details: &mut Fields, entity: &Entity, default_seconds: f32) {
    // SP_func_button and SP_func_door replace a zero wait with the class
    // default. A negative wait is a sentinel, never a duration in ms.
    let wait = entity
        .get("wait")
        .and_then(|s| s.parse::<f32>().ok())
        .filter(|&n| n.is_finite() && n != 0.0)
        .unwrap_or(default_seconds);
    if wait > 0.0 {
        details.insert("return_delay_ms".into(), ((wait * 1000.0) as u32).into());
    }
}

fn button_action(targets: &[&Entity]) -> String {
    if targets.is_empty() {
        return "Moves".into();
    }
    // START_OPEN reverses the endpoints. Avoid inferring a single action
    // for a mix of doors and other targets, or doors in different states.
    if targets
        .iter()
        .all(|e| e.get("classname") == Some(&"func_door"))
    {
        let open = targets.iter().filter(|e| flags(e) & 1 != 0).count();
        let action = if open == 0 {
            "Opens"
        } else if open == targets.len() {
            "Closes"
        } else {
            "Activates"
        };
        return match targets.len() {
            1 => format!("{action} {}", name(targets[0])),
            2 => format!("{action} two doors"),
            count => format!("{action} {count} doors"),
        };
    }
    match targets {
        [one] => format!("Activates {}", name(one)),
        _ => format!("Activates {} targets", targets.len()),
    }
}

fn destination(targets: &[&Entity]) -> Option<String> {
    // Several targets can share an apex, as on oa_spirit3. Keep all links.
    let (first, rest) = targets.split_first()?;
    let point @ [x, y, z] = origin(first)?;
    rest.iter()
        .all(|target| origin(target) == Some(point))
        .then(|| format!("({x}, {y}, {z})"))
}

pub fn annotate(
    details: &mut Fields,
    entity: &Entity,
    class: &str,
    targets: &[&Entity],
    sources: &[&Entity],
) {
    let flags = flags(entity);
    let linked = entity.get("targetname").is_some_and(|s| !s.is_empty());
    let health = entity
        .get("health")
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or_default();
    if health > 0 && matches!(class, "func_button" | "func_door") {
        details.insert("activation_health".into(), health.into());
    }
    let text = match class {
        "func_button" => {
            return_delay(details, entity, 1.0);
            let action = button_action(targets);
            if health > 0 {
                activation(details, "SHOOT");
                format!("{action} when shot.")
            } else {
                activation(details, "TOUCH");
                format!("{action} on contact.")
            }
        }
        "func_door" => {
            return_delay(details, entity, 2.0);
            // An untargeted door gets a proximity trigger unless shootable.
            let action = if flags & 1 == 0 { "Opens" } else { "Closes" };
            if health > 0 {
                activation(details, "SHOOT");
                format!("{action} when shot.")
            } else if linked {
                activation(details, "TARGET");
                match sources {
                    [one] => format!("Door controlled by {}.", name(one)),
                    [] => format!("{action} when triggered."),
                    _ => format!("Door with {} linked controls.", sources.len()),
                }
            } else {
                activation(details, "PROXIMITY");
                format!("{action} when a player approaches.")
            }
        }
        "func_plat" if linked => {
            activation(details, "TARGET");
            "Lift rises when triggered.".into()
        }
        "func_plat" => {
            activation(details, "TOUCH");
            "Lift rises when stepped on.".into()
        }
        "func_train" => "Moves along a path of waypoints.".into(),
        "func_bobbing" => match flags & 3 {
            1 | 3 => "Moves back and forth along X.",
            2 => "Moves back and forth along Y.",
            _ => "Moves up and down.",
        }
        .into(),
        "func_rotating" => "Rotates around a fixed axis.".into(),
        "func_pendulum" => "Swings back and forth around a pivot.".into(),
        "func_static" => "Fixed part of the map.".into(),
        "trigger_teleport" => {
            activation(details, "TOUCH");
            // SPECTATOR restricts the trigger to observers.
            let who = if flags & 1 != 0 {
                "Spectators only"
            } else {
                "Players"
            };
            match destination(targets) {
                Some(point) if flags & 1 == 0 => format!("Teleports to {point}."),
                Some(point) => format!("{who} → {point}."),
                None if targets.len() > 1 => format!("{who} → one of {} exits.", targets.len()),
                None => format!("Teleporter for {}.", who.to_lowercase()),
            }
        }
        "trigger_push" => {
            activation(details, "TOUCH");
            match destination(targets) {
                Some(point) => format!("Launches players toward {point}."),
                None => "Launches players on contact.".into(),
            }
        }
        "trigger_hurt" => {
            activation(details, "TOUCH");
            let damage = entity
                .get("dmg")
                .and_then(|n| n.parse::<i32>().ok())
                .filter(|&n| n != 0)
                .unwrap_or(5);
            format!("Deals {damage} damage per hit on contact.")
        }
        "trigger_multiple" => {
            activation(details, "TOUCH");
            match flags & 3 {
                1 => "Triggered by red team players.",
                2 => "Triggered by blue team players.",
                _ => "Activates linked targets on contact.",
            }
            .into()
        }
        "misc_teleporter_dest" => "Arrival point of a teleporter.".into(),
        "target_position" => "Reference point for a linked object.".into(),
        _ => return,
    };
    details.insert("description".into(), text.into());
}

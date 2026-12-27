use serde_json::Value;

#[rustfmt::skip]
const WEAPONS: &[&str] = &[
    "NONE", "GAUNTLET", "MACHINE_GUN", "SHOTGUN", "GRENADE_LAUNCHER", "ROCKET_LAUNCHER",
    "LIGHTNING_GUN", "RAILGUN", "PLASMA_GUN", "BFG", "GRAPPLING_HOOK", "NAILGUN", "PROX_LAUNCHER",
    "CHAINGUN",
];
#[rustfmt::skip]
pub const POWERUPS: &[&str] = &[
    "NONE", "QUAD", "BATTLE_SUIT", "HASTE", "INVISIBILITY", "REGENERATION", "FLIGHT", "RED_FLAG",
    "BLUE_FLAG", "NEUTRAL_FLAG", "SCOUT", "GUARD", "DOUBLER", "AMMO_REGEN", "INVULNERABILITY",
];
#[rustfmt::skip]
const EVENTS: &[&str] = &[
    "NONE", "FOOTSTEP", "FOOTSTEP_METAL", "FOOTSPLASH", "FOOTWADE", "SWIM", "STEP_4", "STEP_8",
    "STEP_12", "STEP_16", "FALL_SHORT", "FALL_MEDIUM", "FALL_FAR", "JUMP_PAD", "JUMP",
    "WATER_TOUCH", "WATER_LEAVE", "WATER_UNDER", "WATER_CLEAR", "ITEM_PICKUP",
    "GLOBAL_ITEM_PICKUP", "NO_AMMO", "CHANGE_WEAPON", "FIRE_WEAPON", "USE_ITEM_0", "USE_ITEM_1",
    "USE_ITEM_2", "USE_ITEM_3", "USE_ITEM_4", "USE_ITEM_5", "USE_ITEM_6", "USE_ITEM_7",
    "USE_ITEM_8", "USE_ITEM_9", "USE_ITEM_10", "USE_ITEM_11", "USE_ITEM_12", "USE_ITEM_13",
    "USE_ITEM_14", "USE_ITEM_15", "ITEM_RESPAWN", "ITEM_POP", "TELEPORT_IN", "TELEPORT_OUT",
    "GRENADE_BOUNCE", "GENERAL_SOUND", "GLOBAL_SOUND", "GLOBAL_TEAM_SOUND", "BULLET_HIT_FLESH",
    "BULLET_HIT_WALL", "MISSILE_HIT", "MISSILE_MISS", "MISSILE_MISS_METAL", "RAIL_TRAIL",
    "SHOTGUN", "BULLET", "PAIN", "DEATH_1", "DEATH_2", "DEATH_3", "OBITUARY", "POWERUP_QUAD",
    "POWERUP_BATTLE_SUIT", "POWERUP_REGEN", "GIB_PLAYER", "SCORE_PLUM", "MINE_STICK",
    "MINE_TRIGGER", "KAMIKAZE", "OBELISK_EXPLODE", "OBELISK_PAIN", "INVULNERABILITY_IMPACT",
    "JUICED", "LIGHTNING_BOLT", "DEBUG_LINE", "STOP_LOOP_SOUND", "TAUNT", "TAUNT_YES", "TAUNT_NO",
    "TAUNT_FOLLOW_ME", "TAUNT_GET_FLAG", "TAUNT_GUARD_BASE", "TAUNT_PATROL",
];
#[rustfmt::skip]
const ANIMATIONS: &[&str] = &[
    "BOTH_DEATH1", "BOTH_DEAD1", "BOTH_DEATH2", "BOTH_DEAD2", "BOTH_DEATH3", "BOTH_DEAD3",
    "TORSO_GESTURE", "TORSO_ATTACK", "TORSO_ATTACK2", "TORSO_DROP", "TORSO_RAISE", "TORSO_STAND",
    "TORSO_STAND2", "LEGS_WALKCR", "LEGS_WALK", "LEGS_RUN", "LEGS_BACK", "LEGS_SWIM", "LEGS_JUMP",
    "LEGS_LAND", "LEGS_JUMPB", "LEGS_LANDB", "LEGS_IDLE", "LEGS_IDLECR", "LEGS_TURN",
    "TORSO_GETFLAG", "TORSO_GUARDBASE", "TORSO_PATROL", "TORSO_FOLLOWME", "TORSO_AFFIRMATIVE",
    "TORSO_NEGATIVE", "MAX_ANIMATIONS", "LEGS_BACKCR", "LEGS_BACKWALK",
];

#[rustfmt::skip]
const FLAGS: [&str; 19] = [
    "DEAD", "TICKING", "TELEPORT_BIT", "AWARD_EXCELLENT", "PLAYER_EVENT_OR_BOUNCE", "BOUNCE_HALF",
    "AWARD_GAUNTLET", "NO_DRAW", "FIRING", "KAMIKAZE", "MOVER_STOP", "AWARD_CAPTURE", "TALK",
    "CONNECTION", "VOTED", "AWARD_IMPRESSIVE", "AWARD_DEFEND", "AWARD_ASSIST", "AWARD_DENIED",
];

#[rustfmt::skip]
const MOVEMENT: &[&str] = &[
    "DUCKED", "JUMP_HELD", "", "BACKWARDS_JUMP", "BACKWARDS_RUN", "LAND", "KNOCKBACK", "",
    "WATER_JUMP", "RESPAWNED", "USE_ITEM_HELD", "GRAPPLE_PULL", "FOLLOW", "SCOREBOARD",
    "INVULNERABILITY_EXPANSION", "ELIMINATION_WARMUP",
];

pub fn mask_names(bits: u32, names: &[&str]) -> String {
    let labels: Vec<_> = names
        .iter()
        .enumerate()
        .filter_map(|(i, name)| (bits & (1 << i) != 0 && !name.is_empty()).then_some(*name))
        .collect();
    if bits == 0 {
        "NONE".into()
    } else if labels.is_empty() {
        "UNKNOWN".into()
    } else {
        labels.join(" | ")
    }
}

pub fn mask(bits: u32, names: &[&str]) -> Value {
    format!("0x{bits:02X}: {}", mask_names(bits, names)).into()
}

fn label(index: u32, list: &[&str]) -> Value {
    list.get(index as usize)
        .map(|name| Value::from(*name))
        .unwrap_or_else(|| index.into())
}

pub fn team(id: u32) -> Value {
    label(id, &["FREE", "RED", "BLUE", "SPECTATOR"])
}

#[rustfmt::skip]
pub fn game_type(id: u32) -> Value {
    label(id, &[
        "FREE_FOR_ALL", "DUEL", "SINGLE_PLAYER", "TEAM_DEATHMATCH", "CAPTURE_THE_FLAG",
        "ONE_FLAG_CTF", "OVERLOAD", "HARVESTER", "ELIMINATION", "CTF_ELIMINATION",
        "LAST_MAN_STANDING", "DOUBLE_DOMINATION", "DOMINATION",
    ])
}

#[rustfmt::skip]
pub fn means_of_death(id: u32) -> Value {
    label(id, &[
        "UNKNOWN", "SHOTGUN", "GAUNTLET", "MACHINE_GUN", "GRENADE", "GRENADE_SPLASH",
        "ROCKET", "ROCKET_SPLASH", "PLASMA", "PLASMA_SPLASH", "RAILGUN", "LIGHTNING",
        "BFG", "BFG_SPLASH", "WATER", "SLIME", "LAVA", "CRUSH", "TELEFRAG", "FALLING",
        "SUICIDE", "TARGET_LASER", "TRIGGER_HURT", "NAIL", "CHAINGUN", "PROXIMITY_MINE",
        "KAMIKAZE", "JUICED", "GRAPPLE",
    ])
}

pub fn event(id: u32) -> String {
    EVENTS
        .get(id as usize)
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("Event #{id}"))
}

// SOLID_BMODEL refers to the map's collision model. Otherwise the three bytes
// encode the horizontal radius, distance below the origin and top Z biased by 32.
pub fn solid(n: u32) -> Value {
    match n {
        0 => "NON_SOLID".into(),
        0xFF_FFFF => "BRUSH_MODEL".into(),
        _ => {
            let radius = n & 255;
            let bottom = -((n >> 8 & 255) as i32);
            let top = (n >> 16) as i32 - 32;
            format!("BOX (X/Y ±{radius}, Z {bottom}..{top})").into()
        }
    }
}

#[rustfmt::skip]
pub fn team_sound(id: u32) -> Value {
    label(id, &[
        "RED_CAPTURE", "BLUE_CAPTURE", "RED_RETURN", "BLUE_RETURN", "RED_TAKEN", "BLUE_TAKEN",
        "RED_OBELISK_ATTACKED", "BLUE_OBELISK_ATTACKED", "RED_SCORED", "BLUE_SCORED",
        "RED_TOOK_LEAD", "BLUE_TOOK_LEAD", "TEAMS_TIED", "KAMIKAZE",
    ])
}

pub fn value(key: &str, n: u32) -> Value {
    match key {
        "trajectory" | "angular_trajectory" => label(
            n,
            &[
                "STATIONARY",
                "INTERPOLATE",
                "LINEAR",
                "LINEAR_STOP",
                "SINE",
                "GRAVITY",
            ],
        ),
        "movement_type" => label(
            n,
            &[
                "NORMAL",
                "NO_CLIP",
                "SPECTATOR",
                "DEAD",
                "FREEZE",
                "INTERMISSION",
                "SINGLE_PLAYER_INTERMISSION",
            ],
        ),
        "weapon_state" => label(n, &["READY", "RAISING", "DROPPING", "FIRING"]),
        "movement_direction" => label(
            n,
            &[
                "FORWARD",
                "FORWARD_LEFT",
                "LEFT",
                "BACK_LEFT",
                "BACK",
                "BACK_RIGHT",
                "RIGHT",
                "FORWARD_RIGHT",
            ],
        ),
        "torso_animation" | "legs_animation" => label(n & 0x7f, ANIMATIONS),
        "flags" => mask(n, &FLAGS),
        "movement_flags" => mask(n, MOVEMENT),
        "powerups" => mask(n, POWERUPS),
        "weapon" => label(n, WEAPONS),
        // The two high event bits distinguish consecutive occurrences.
        "event" | "external_event" | "event_0" | "event_1" => event(n & 255).into(),
        "ground_entity_id" if n == 1023 => "AIR".into(),
        "ground_entity_id" if n == 1022 => "WORLD".into(),
        _ => n.into(),
    }
}

// A few entityState_t slots change units or meaning by eType. Keep the
// original values in the delta base in case the server reuses the entity.
pub fn entity_field(
    kind: u64,
    key: &str,
    raw: &Value,
    camera: bool,
) -> Option<(&'static str, Value)> {
    let n = || raw.as_u64().unwrap_or_default();
    Some(match (kind, key) {
        // target_laser traces from the beam origin to origin2.
        (5, "origin2_x") => ("end_x", raw.clone()),
        (5, "origin2_y") => ("end_y", raw.clone()),
        (5, "origin2_z") => ("end_z", raw.clone()),
        // A misc_portal_camera packs one turn into the clientNum byte.
        (_, "client_id") if kind == 6 || camera => {
            ("camera_roll_deg", (n() as f64 * 360.0 / 256.0).into())
        }
        (6, "powerups") => ("camera_swing", (n() != 0).into()),
        (6, "frame") => ("camera_rotation_speed", raw.clone()),
        (6, "event_parameter") => ("camera_direction_index", raw.clone()),
        (6, "origin2_x") => ("camera_x", raw.clone()),
        (6, "origin2_y") => ("camera_y", raw.clone()),
        (6, "origin2_z") => ("camera_z", raw.clone()),
        // CG_Speaker uses frame and clientNum as tenths of a second.
        (7, "client_id") => ("interval_variation_ms", (n() * 100).into()),
        (7, "frame") => ("interval_ms", (n() * 100).into()),
        // AimAtTarget stores launch velocity in origin2, not a destination.
        (8, "origin2_x") => ("launch_velocity_x", raw.clone()),
        (8, "origin2_y") => ("launch_velocity_y", raw.clone()),
        (8, "origin2_z") => ("launch_velocity_z", raw.clone()),
        // ScorePlum stores a signed score in the time slot of ET_EVENTS + EV_SCOREPLUM.
        (_, "time_ms") if kind as usize == super::world::EVENTS + 65 => {
            ("score_delta", (n() as i32).into())
        }
        (_, "flags") if raw.is_u64() => {
            let mut names = FLAGS;
            if kind == 3 {
                names[4] = "BOUNCE";
            } else if kind as usize >= super::world::EVENTS {
                names[4] = "PLAYER_EVENT";
            }
            ("flags", mask(n() as u32, &names))
        }
        (_, "powerups") => ("powerups", value("powerups", n() as u32)),
        _ => return None,
    })
}

pub fn stat(group: &str, index: usize, baseq3: bool) -> String {
    let names: &[&str] = match group {
        // OpenArena 0.8.8 reserves slot 2 for a persistent powerup. Base
        // Quake III omits that slot and shifts the remaining stats down.
        "stats" if baseq3 => &[
            "health",
            "holdable_item",
            "weapons",
            "armor",
            "dead_yaw",
            "ready_clients",
            "max_health",
        ],
        "stats" => &[
            "health",
            "holdable_item",
            "persistent_powerup",
            "weapons",
            "armor",
            "dead_yaw",
            "ready_clients",
            "max_health",
        ],
        "persistent" => &[
            "score",
            "hits",
            "rank",
            "team",
            "spawn_count",
            "events",
            "attacker_id",
            "target_armor",
            "deaths",
            "impressive",
            "excellent",
            "defend",
            "assist",
            "gauntlet_kills",
            "captures",
        ],
        "ammo" => WEAPONS,
        _ => POWERUPS,
    };
    names
        .get(index)
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| format!("slot_{index}"))
}

pub fn stat_value(group: &str, key: &str, n: i32) -> Value {
    if group == "ammo" && n == -1 {
        return "UNLIMITED".into();
    }
    match key {
        "team" => team(n as u32),
        "weapons" => mask(n as u16 as u32, WEAPONS),
        "events" => mask(
            n as u16 as u32,
            &["DENIED_REWARD", "GAUNTLET_REWARD", "HOLY_SHIT"],
        ),
        "ready_clients" => mask(
            n as u16 as u32,
            &[
                "SLOT_0", "SLOT_1", "SLOT_2", "SLOT_3", "SLOT_4", "SLOT_5", "SLOT_6", "SLOT_7",
                "SLOT_8", "SLOT_9", "SLOT_10", "SLOT_11", "SLOT_12", "SLOT_13", "SLOT_14",
                "SLOT_15",
            ],
        ),
        "holdable_item" | "persistent_powerup" if n == 0 => "NONE".into(),
        "holdable_item" | "persistent_powerup" if n > 0 => super::items::name(n as usize).into(),
        // PERS_ATTACKEE_ARMOR packs the target's health and armor into one short.
        "target_armor" => format!("{} HP / {} armor", (n >> 8) & 255, n & 255).into(),
        _ => n.into(),
    }
}

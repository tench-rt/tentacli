use anyhow::{Result, ensure};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

use crate::client::{CtxMap, ObjectRow, ObjectSource};

use super::{Session, items, labels, map, player};

mod entity;

pub type Fields = Map<String, Value>;
pub type Entities = BTreeMap<u16, Arc<Fields>>;

// Ten-bit entity numbers reserve the top two values for the map and "none".
pub const WORLD: u16 = 1022;
pub const END: u16 = 1023;
pub const MAX_CLIENTS: u16 = 64;
// G_InitGame reserves MAX_CLIENTS slots, then InitBodyQue allocates eight
// reusable bodies before spawning the map. A body keeps the player's clientNum.
const BODY_QUEUE: std::ops::Range<u16> = MAX_CLIENTS..MAX_CLIENTS + 8;
const MODELS: u16 = 32;
pub const PLAYERS: u16 = 544; // CS_MODELS + 256 model slots + 256 sound slots
// Temporary game events are transmitted as ET_EVENTS + the event number.
pub const EVENTS: usize = 13;

#[derive(Clone, Default)]
pub struct GameState {
    pub client_id: u16,
    pub server_id: u32,
    pub configs: BTreeMap<u16, Arc<str>>,
    pub baselines: Entities,
    pub map_data: Arc<map::MapData>,
    pub portal_links: BTreeMap<u16, u16>,
}

#[derive(Default)]
pub struct Snapshot {
    pub sequence: u32,
    pub player: Fields,
    pub entities: Entities,
}

// PMF_FOLLOW means the server copied a different client's entire playerState.
// In a zero-based delta the clientNum for slot zero can be omitted.
pub fn followed_id(fields: &Fields) -> Option<u16> {
    if fields.get("following_player") != Some(&Value::Bool(true)) {
        return None;
    }
    let slot = fields.get("client_id").and_then(Value::as_u64).unwrap_or(0);
    (slot < u64::from(MAX_CLIENTS)).then_some(slot as u16)
}

pub fn info<'a>(s: &'a str, key: &str) -> Option<&'a str> {
    s.get(info_range(s, key)?)
}

pub fn info_range(s: &str, key: &str) -> Option<std::ops::Range<usize>> {
    let text = s.trim_start_matches('\\');
    let mut start = s.len() - text.len();
    let mut parts = text.split('\\');
    while let (Some(k), Some(v)) = (parts.next(), parts.next()) {
        start += k.len() + 1;
        if k.eq_ignore_ascii_case(key) {
            return Some(start..start + v.len());
        }
        start += v.len() + 1;
    }
    None
}

pub fn plain(text: &str) -> String {
    // The Q3 color escape is a caret followed by a non-caret character.
    let mut chars = text.chars().peekable();
    let mut result = String::new();
    while let Some(c) = chars.next() {
        if c == '^' && chars.peek().is_some_and(|&ch| ch != '^') {
            chars.next();
        } else if !c.is_control() {
            result.push(c);
        }
    }
    result
}

impl GameState {
    pub fn config(&self, index: u16) -> &str {
        self.configs.get(&index).map_or("", |s| s.as_ref())
    }

    pub fn update(&mut self, index: u16, text: &str) -> Result<()> {
        ensure!(index < 1024, "Invalid configstring index {index}");
        if index == 0 && info(text, "mapname") != Some(self.map()) {
            self.map_data = Arc::default();
            self.portal_links.clear();
        }
        if index == 1 {
            self.server_id = info(text, "sv_serverid")
                .ok_or_else(|| anyhow::anyhow!("Missing sv_serverid"))?
                .parse::<i32>()? as u32;
        }
        if text.is_empty() {
            self.configs.remove(&index);
        } else {
            self.configs.insert(index, Arc::from(text));
        }
        Ok(())
    }

    pub fn map(&self) -> &str {
        info(self.config(0), "mapname").unwrap_or_default()
    }

    pub fn baseq3(&self, protocol: u16) -> bool {
        // CS_GAME_VERSION identifies the game module independently of netchan.
        match self.config(20).split('-').next() {
            Some("baseq3") => true,
            Some("baseoa") => false,
            _ => protocol == 68,
        }
    }

    pub fn player(&self, id: u16) -> &str {
        if id < MAX_CLIENTS {
            self.config(PLAYERS + id)
        } else {
            ""
        }
    }

    pub fn player_name(&self, id: u16) -> String {
        if id == WORLD {
            return "World".into();
        }
        info(self.player(id), "n")
            .map(plain)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("Player #{id}"))
    }

    // ET_MOVER and the two predicted trigger types reference inline BSP
    // models. An item with the same model index uses a different namespace.
    pub(super) fn brush(&self, fields: &Fields) -> Option<&map::Brush> {
        if !matches!(fields.get("entity_type")?.as_u64()?, 4 | 8 | 9) {
            return None;
        }
        let index = fields.get("model_index")?.as_u64()? as u16;
        self.map_data.brushes.get(&index)
    }

    pub fn annotate_map(&self, data: &mut Value, snapshot: Option<&Snapshot>) {
        if self.map_data.is_empty() {
            return;
        }
        for (path, states) in [
            ("/gamestate/baselines", Some(&self.baselines)),
            ("/snapshot/entities", snapshot.map(|s| &s.entities)),
        ] {
            let (Some(states), Some(rows)) =
                (states, data.pointer_mut(path).and_then(Value::as_array_mut))
            else {
                continue;
            };
            for row in rows.iter_mut().filter_map(Value::as_object_mut) {
                let Some(id) = row.get("entity_id").and_then(Value::as_u64) else {
                    continue;
                };
                let Some(fields) = states.get(&(id as u16)) else {
                    continue;
                };
                if row.get("object_type").is_some_and(|kind| kind == "Item") {
                    self.annotate_item(row, fields);
                } else if let Some(brush) = self.brush(fields) {
                    row.insert("name".into(), brush.name.clone().into());
                    // Discard the pre-load fallback even for an unknown mod class.
                    row.shift_remove("description");
                    row.extend(brush.details.clone());
                }
            }
        }
    }

    // eventParm is meaningful only in combination with the current event.
    // Both can be inherited independently from the delta base. A zero slot
    // can also be implicit when an event is encoded against a zero baseline.
    pub fn event_details(&self, row: &mut Value, fields: &Fields) {
        let temporary = row["object_type"] == "Event";
        let event = if temporary {
            row["name"].as_str()
        } else {
            fields.get("event").and_then(Value::as_str)
        };
        let number = |key: &str| fields.get(key).and_then(Value::as_u64).unwrap_or_default() as u16;
        let param = number("event_parameter");
        let other = number("other_entity_id");
        let player = |row: &mut Value, key: &str, id| {
            row[format!("{key}_id")] = Value::from(id);
            row[format!("{key}_name")] = self.player_name(id).into();
        };
        // SendPendingPredictableEvents copies the player's slot to otherEntityNum.
        let actor = temporary
            && (number("flags") & 0x10 != 0
                || matches!(event, Some("ITEM_PICKUP" | "FIRE_WEAPON" | "JUMP_PAD")));
        match event {
            // TeleportPlayer uses clientNum for both temporary effects.
            // These packets identify the player, not the portal entity.
            Some("TELEPORT_IN" | "TELEPORT_OUT") if temporary => {
                player(row, "actor", number("client_id"));
                let [x, y, z] = position(fields);
                row["location"] = format!("({x}, {y}, {z})").into();
            }
            Some("OBITUARY") => {
                player(row, "victim", other);
                player(row, "killer", number("other_entity_id_2"));
                row["means_of_death"] = labels::means_of_death(param.into());
            }
            Some("BULLET_HIT_FLESH") => {
                player(row, "shooter", other);
                player(row, "target", param);
            }
            Some("BULLET_HIT_WALL" | "BULLET") => player(row, "shooter", other),
            Some("SHOTGUN") => {
                player(row, "shooter", other);
                // ShotgunPattern reconstructs the pellet paths from this byte.
                row["spread_seed"] = param.into();
            }
            Some("RAIL_TRAIL") => player(row, "shooter", number("client_id")),
            Some("MISSILE_HIT") => {
                player(row, "target", other);
                row["impact_direction_index"] = param.into();
            }
            Some("ITEM_PICKUP" | "GLOBAL_ITEM_PICKUP") if param > 0 => {
                row["item_name"] = items::name(param as usize).into();
            }
            Some("PAIN") => row["remaining_health"] = param.into(),
            Some("GLOBAL_TEAM_SOUND") => row["team_sound"] = labels::team_sound(param.into()),
            Some("SCORE_PLUM") if temporary => player(row, "actor", other),
            Some("GENERAL_SOUND" | "GLOBAL_SOUND") => {
                if let Some(sound) = self.sound(param.into()) {
                    row["sound_name"] = sound.into();
                }
            }
            _ => {}
        }
        if actor {
            player(row, "actor", other);
        }
    }
}

pub fn config_json(index: u16, text: &str) -> Value {
    let kind = match index {
        0 => "SERVER_INFO",
        1 => "SYSTEM_INFO",
        2 => "MUSIC",
        3 => "MESSAGE",
        4 => "MOTD",
        5 => "WARMUP",
        6 => "SCORE_1",
        7 => "SCORE_2",
        8 => "VOTE_TIME",
        9 => "VOTE",
        10 => "VOTE_YES",
        11 => "VOTE_NO",
        12..=13 => "TEAM_VOTE_TIME",
        14..=15 => "TEAM_VOTE",
        16..=17 => "TEAM_VOTE_YES",
        18..=19 => "TEAM_VOTE_NO",
        20 => "GAME_VERSION",
        21 => "LEVEL_START_TIME",
        22 => "INTERMISSION",
        23 => "FLAG_STATUS",
        24 => "SHADER_STATE",
        25 => "BOT_INFO",
        27 => "ITEMS",
        32..=287 => "MODEL",
        288..=543 => "SOUND",
        544..=607 => "PLAYER",
        608..=671 => "LOCATION",
        672..=735 => "PARTICLE",
        _ => "CONFIGSTRING",
    };
    let mut value = json!({"index": index, "kind": kind});
    if (PLAYERS..PLAYERS + MAX_CLIENTS).contains(&index) {
        value["client_id"] = (index - PLAYERS).into();
        if let Some(name) = info(text, "n") {
            value["name"] = plain(name).into();
        }
        player_details(&mut value, text);
    }
    if kind == "LOCATION" {
        // target_location_linkup publishes the map author's label by location ID.
        value["location_id"] = (index - 608).into();
        value["name"] = plain(text).into();
    }
    if index == 0 {
        if let Some(hostname) = info(text, "sv_hostname") {
            value["server_name"] = plain(hostname).into();
        }
        if let Some(map) = info(text, "mapname") {
            value["map"] = map.into();
        }
        if let Some(mode) = info(text, "g_gametype").and_then(|n| n.parse().ok()) {
            value["game_type"] = labels::game_type(mode);
        }
        for (key, name) in [
            ("sv_maxclients", "max_clients"),
            ("fraglimit", "frag_limit"),
            ("timelimit", "time_limit_minutes"),
        ] {
            if let Some(n) = info(text, key).and_then(|v| v.parse::<u32>().ok()) {
                value[name] = n.into();
            }
        }
    } else if index == 1
        && let Some(pure) = info(text, "sv_pure")
    {
        value["pure"] = (pure != "0").into();
    }
    value["value"] = text.into();
    value
}

fn player_details(value: &mut Value, profile: &str) {
    if let Some(team) = info(profile, "t").and_then(|v| v.parse().ok()) {
        value["team"] = labels::team(team);
    }
    if let Some(model) = info(profile, "model") {
        value["model"] = model.into();
    }
    // The game module advertises a skill level only for server-side bots.
    if let Some(skill) = info(profile, "skill").and_then(|v| v.trim().parse::<f32>().ok())
        && skill.is_finite()
    {
        value["is_bot"] = true.into();
        value["bot_skill"] = json!(skill);
    }
}

// trDelta can retain the previous velocity when a binary mover comes to rest.
pub fn motion(fields: &Fields) -> &'static str {
    let active = |key| fields.get(key).is_some_and(|v| v != "STATIONARY");
    if active("trajectory") {
        "Moving"
    } else if active("angular_trajectory") {
        "Rotating"
    } else {
        "Stationary"
    }
}

pub fn position(fields: &Fields) -> [f32; 3] {
    ["x", "y", "z"].map(|k| fields.get(k).and_then(Value::as_f64).unwrap_or_default() as f32)
}

pub fn source() -> ObjectSource {
    ObjectSource {
        list,
        inspect,
        // Zero is a valid player slot. The last two entity numbers are sentinels.
        is_id: |key, id| match key {
            "entity_id" | "trigger_id" | "matched_item_id" | "camera_id" | "portal_id"
            | "other_entity_id" | "other_entity_id_2" | "ground_entity_id"
            | "jump_pad_entity_id" => id < WORLD as u64,
            "client_id" | "following_id" | "attacker_id" | "victim_id" | "killer_id"
            | "target_id" | "shooter_id" | "actor_id" | "last_actor_id" => id < MAX_CLIENTS as u64,
            _ => false,
        },
        type_label: |key, value| (key == "object_type").then_some(value),
    }
}

fn current(ctx: &CtxMap) -> Option<(&GameState, &Snapshot)> {
    let state = ctx.get::<Session>()?;
    Some((state.game.as_deref()?, state.snapshots.back()?.as_ref()))
}

// Inline brush coordinates are relative to the map geometry. A missing
// model makes a zero translation insufficient to locate the object.
fn game_position(game: &GameState, fields: &Fields) -> Option<[f32; 3]> {
    let point = position(fields);
    if matches!(
        fields.get("entity_type").and_then(Value::as_u64),
        Some(4 | 8 | 9)
    ) {
        let brush = game.brush(fields)?;
        Some(std::array::from_fn(|i| brush.center[i] + point[i]))
    } else {
        Some(point)
    }
}

fn object_row(game: &GameState, id: u16, fields: &Fields, player: bool) -> ObjectRow {
    let (kind, name) = game.describe(id, fields, player);
    ObjectRow {
        id: id.into(),
        kind,
        name,
        position: if player {
            Some(position(fields))
        } else {
            game_position(game, fields)
        },
    }
}

fn list(ctx: &CtxMap) -> Vec<ObjectRow> {
    let Some((game, snapshot)) = current(ctx) else {
        return Vec::new();
    };
    let row = |id, fields: &Fields, player| object_row(game, id, fields, player);
    let followed = followed_id(&snapshot.player).filter(|&id| id != game.client_id);
    let mut rows =
        Vec::with_capacity(snapshot.entities.len() + 1 + usize::from(followed.is_some()));
    rows.push(row(game.client_id, &snapshot.player, true));
    if let Some(id) = followed {
        rows.push(row(id, &snapshot.player, true));
    }
    for (&id, fields) in &snapshot.entities {
        if id != game.client_id && Some(id) != followed {
            rows.push(row(id, fields, false));
        }
    }
    rows
}

pub(super) fn lookup(ctx: &CtxMap, id: u64) -> Option<(ObjectRow, Value)> {
    let (game, snapshot) = current(ctx)?;
    let id = u16::try_from(id).ok()?;
    let player = id == game.client_id || followed_id(&snapshot.player) == Some(id);
    let fields = if player {
        &snapshot.player
    } else {
        snapshot.entities.get(&id)?.as_ref()
    };
    Some((
        object_row(game, id, fields, player),
        inspect(ctx, id.into())?,
    ))
}

fn inspect(ctx: &CtxMap, id: u64) -> Option<Value> {
    let (game, snapshot) = current(ctx)?;
    let id = u16::try_from(id).ok()?;
    let own = id == game.client_id;
    let followed = followed_id(&snapshot.player).filter(|&slot| slot != game.client_id);
    let player_state = followed.unwrap_or(game.client_id) == id;
    let fields = if own || player_state {
        &snapshot.player
    } else {
        snapshot.entities.get(&id)?.as_ref()
    };
    let mut view = game.entity_details(id, fields, own || player_state);
    view["map"] = game.map().into();
    if own {
        view["is_self"] = true.into();
    }
    if view["object_type"] == "Player" {
        player_details(&mut view, game.player(id));
        if own && let Some(slot) = followed {
            view["spectator_mode"] = "FOLLOW".into();
            view["following_id"] = slot.into();
            view["description"] = format!("Following {}.", game.player_name(slot)).into();
            // The camera shares the target's position, not their inventory or health.
            for (key, n) in ["x", "y", "z"].into_iter().zip(position(fields)) {
                view[key] = n.into();
            }
            return Some(view);
        }
        if own && view["team"] == "SPECTATOR" {
            if fields
                .get("movement_type")
                .is_some_and(|v| v == "SPECTATOR")
            {
                view["spectator_mode"] = "FREE".into();
                view["description"] = "Free spectator camera.".into();
            }
        } else {
            if view["is_bot"] == true && view.get("description").is_none() {
                view["description"] = "Server-controlled player.".into();
            }
            if Some(id) == followed {
                view["followed"] = true.into();
            } else if !player_state {
                view["stats_info"] = "Health, armor and ammo require FOLLOW.".into();
            }
            player::summary(&mut view, fields, player_state);
            if let Some(ground) = fields.get("ground_entity_id") {
                view["ground"] = player::ground(ground, game, snapshot).into();
            }
        }
    }
    game.event_details(&mut view, fields);
    let brush = matches!(
        view["object_type"].as_str(),
        Some("Mover" | "PushTrigger" | "TeleportTrigger")
    );
    if view["object_type"] == "Mover" {
        view["motion"] = motion(fields).into();
    }
    if brush {
        ctx.get::<Session>()?
            .triggers
            .inspect(game, id, fields, &mut view);
    }
    let coords = if brush {
        ["offset_x", "offset_y", "offset_z"]
    } else {
        ["x", "y", "z"]
    };
    for (key, n) in coords.into_iter().zip(position(fields)) {
        view[key] = n.into();
    }
    // For two-position movers trDuration is the travel time of one leg.
    // The BSP wait is the separate delay before starting the return trip.
    let timed_mover = matches!(
        view["map_class"].as_str(),
        Some("func_button" | "func_door" | "func_plat")
    );
    let entity_type = fields
        .get("entity_type")
        .and_then(Value::as_u64)
        .unwrap_or_default();
    let camera = view["object_type"] == "Camera";
    for (key, value) in fields {
        let key = match key.as_str() {
            "x" | "y" | "z" if brush => continue,
            "duration_ms" if timed_mover => "movement_duration_ms",
            key => key,
        };
        if let Some((label, display)) = labels::entity_field(entity_type, key, value, camera) {
            view[label] = display;
        } else {
            view[key] = value.clone();
        }
    }
    if let (Some(event), Some(item)) = (view["event"].as_str(), view["item_name"].as_str()) {
        view["event"] = format!("{event} · {item}").into();
    }
    Some(view)
}

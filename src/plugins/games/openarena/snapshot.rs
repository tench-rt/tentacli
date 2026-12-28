use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::sync::Arc;

use super::decode::Decoder;
use super::opcodes::ServerOpcode as Opcode;
use super::world::{self, END, Fields, GameState, MAX_CLIENTS, Snapshot, WORLD};
use super::{Session, delta, items, labels, player};

// Only these recent netchan sequences are eligible delta bases (PACKET_BACKUP).
const PACKET_BACKUP: usize = 32;
const NOT_ACTIVE: u32 = 2;

fn append_fields(d: &mut Decoder, row: &mut Value, state: Option<&Fields>, fields: Fields) {
    let kind = state
        .unwrap_or(&fields)
        .get("entity_type")
        .and_then(Value::as_u64);
    let unknown_type = state.is_none() && kind.is_none();
    let camera = row["object_type"] == "Camera";
    let fields = fields.into_iter().map(|(key, value)| {
        // A missing delta base leaves the role of clientNum and powerups unknown.
        if unknown_type && key == "client_id" {
            d.rename(&key, "client_num");
            ("client_num".into(), value)
        } else if unknown_type && key == "powerups" {
            (key, value)
        } else if let Some((label, display)) =
            labels::entity_field(kind.unwrap_or_default(), &key, &value, camera)
        {
            if label != key {
                d.rename(&key, label);
            }
            (label.into(), display)
        } else {
            (key, value)
        }
    });
    row.as_object_mut().unwrap().extend(fields);
}

fn describe(
    d: &mut Decoder,
    game: &GameState,
    id: u16,
    fields: &Fields,
    changes: &Fields,
) -> Value {
    let mut row = game.entity_details(id, fields, false);
    let temporary = row["object_type"] == "Event";
    for (alias, key) in [
        ("item_type", "model_index"),
        ("dropped", "model_index_2"),
        ("team", "model_index"),
        ("health_percent", "model_index_2"),
        ("shooter_id", "other_entity_id"),
    ] {
        if row.get(alias).is_some() && changes.contains_key(key) {
            d.alias(key, alias);
        }
    }
    if temporary || changes.contains_key("event") || changes.contains_key("event_parameter") {
        game.event_details(&mut row, fields);
        let event = if temporary {
            row["name"].as_str()
        } else {
            fields.get("event").and_then(Value::as_str)
        };
        for (alias, key) in [
            ("victim_id", "other_entity_id"),
            ("killer_id", "other_entity_id_2"),
            (
                "actor_id",
                if matches!(event, Some("TELEPORT_IN" | "TELEPORT_OUT")) {
                    "client_id"
                } else {
                    "other_entity_id"
                },
            ),
            (
                "shooter_id",
                if event == Some("RAIL_TRAIL") {
                    "client_id"
                } else {
                    "other_entity_id"
                },
            ),
            (
                "target_id",
                if event == Some("BULLET_HIT_FLESH") {
                    "event_parameter"
                } else {
                    "other_entity_id"
                },
            ),
            ("means_of_death", "event_parameter"),
            ("item_name", "event_parameter"),
            ("impact_direction_index", "event_parameter"),
            ("spread_seed", "event_parameter"),
            ("remaining_health", "event_parameter"),
            ("team_sound", "event_parameter"),
        ] {
            if row.get(alias).is_some() {
                d.alias(key, alias);
            }
        }
    }
    if row.get("sound_name").is_some() {
        let triggered = matches!(
            fields.get("event").and_then(Value::as_str),
            Some("GENERAL_SOUND" | "GLOBAL_SOUND")
        );
        let looping = fields
            .get("loop_sound")
            .and_then(Value::as_u64)
            .is_some_and(|id| id != 0);
        let source = if row["object_type"] == "Speaker" && looping && !triggered {
            "loop_sound"
        } else {
            "event_parameter"
        };
        d.alias(source, "sound_name");
    }
    row
}

pub fn gamestate(d: &mut Decoder, session: &mut Session) -> Result<Value> {
    let mut game = GameState::default();
    let command_seq = d.number("server_command_sequence", 32)?;
    if command_seq != session.server_command_seq {
        session.server_command_seq = command_seq;
        session.server_command = "".into();
    }
    let mut configs = Vec::new();
    let mut baseline_ids = Vec::new();
    let mut size = 0;
    loop {
        let start = d.input.decoded.bit;
        match d.input.byte()? {
            Opcode::SVC_CONFIGSTRING => {
                let key = format!("configstrings/{}", configs.len());
                let (index, text_start, text) = d.field_from(&key, start, |d| {
                    let index = d.number("index", 16)? as u16;
                    let text_start = d.input.decoded.bit;
                    Ok((index, text_start, d.string("value", 8192)?))
                })?;
                size += text.len() + 1;
                ensure!(
                    size <= 16000,
                    "OpenArena gamestate exceeds MAX_GAMESTATE_CHARS"
                );
                game.update(index, &text)?;
                let config = world::config_json(index, &text);
                d.scope(&key, |d| d.config_fields(&config, &text, text_start));
                if index == 0 {
                    d.alias(&format!("{key}/map"), "map");
                } else if index == 1
                    && let Some(range) = world::info_range(&text, "sv_serverid")
                {
                    d.substring("server_id", text_start, range);
                }
                configs.push(config);
            }
            Opcode::SVC_BASELINE => {
                let key = format!("baselines/{}", baseline_ids.len());
                baseline_ids.push(d.field_from(&key, start, |d| {
                    let id = d.number("entity_id", 10)? as u16;
                    ensure!(
                        id < WORLD && !game.baselines.contains_key(&id),
                        "Invalid entity baseline {id}"
                    );
                    let state = delta::entity(d)?
                        .ok_or_else(|| anyhow::anyhow!("Removed baseline {id}"))?;
                    game.baselines.insert(id, Arc::new(state));
                    Ok(id)
                })?);
            }
            Opcode::SVC_EOF => {
                d.field_from("gamestate_end", start, |_| Ok(()))?;
                break;
            }
            unknown => anyhow::bail!("Unexpected gamestate opcode {unknown}"),
        }
    }
    let client = d.number("client_id", 32)?;
    ensure!(client < MAX_CLIENTS.into(), "Invalid client slot {client}");
    game.client_id = client as u16;
    let feed = d.number("checksum_feed", 32)?;
    // A portal may reference a later camera. Label both in wire order.
    game.link_cameras();
    let mut baselines = Vec::with_capacity(baseline_ids.len());
    for (i, id) in baseline_ids.into_iter().enumerate() {
        let fields = game.baselines[&id].as_ref();
        baselines.push(d.scope(&format!("baselines/{i}"), |d| {
            let mut row = describe(d, &game, id, fields, fields);
            append_fields(d, &mut row, Some(fields), fields.clone());
            row
        }));
    }
    let result = json!({
        "server_command_sequence": command_seq,
        "map": game.map(),
        "server_id": game.server_id,
        "client_id": client,
        "checksum_feed": feed,
        "configstrings": configs,
        "baselines": baselines,
        "gamestate_end": "SVC_EOF",
    });
    session.game = Some(Arc::new(game));
    session.reset_map();
    session.long_config = None;
    Ok(result)
}

fn entity(
    d: &mut Decoder,
    game: &GameState,
    snapshot: &mut Snapshot,
    last: Option<&Snapshot>,
    id: u16,
) -> Result<Value> {
    let visible = last
        .and_then(|frame| frame.entities.get(&id))
        .map(Arc::as_ref);
    let previous = snapshot.entities.get(&id);
    let known = previous.or_else(|| game.baselines.get(&id));
    let Some(changes) = delta::entity(d)? else {
        let mut row = visible.or(known.map(Arc::as_ref)).map_or_else(
            || json!({"entity_id": id}),
            |fields| game.entity_details(id, fields, false),
        );
        row["change"] = "REMOVE".into();
        if visible.is_some() {
            row["visibility"] = "LEFT_VIEW".into();
        }
        snapshot.entities.remove(&id);
        return Ok(row);
    };
    let mut updated = known.cloned().unwrap_or_default();
    if !changes.is_empty() {
        delta::update(Arc::make_mut(&mut updated), &changes);
    }
    let mut row = describe(d, game, id, &updated, &changes);
    row["change"] = if previous.is_some() { "UPDATE" } else { "ADD" }.into();
    // The delta base can be several frames old. Compare against the last
    // accepted frame for transitions, including repeated full snapshots.
    if visible.is_none() && (last.is_some() || row["object_type"] == "Player") {
        row["visibility"] = "ENTERED_VIEW".into();
    }
    if let Some(old) = visible {
        // A gib can switch ET_PLAYER to ET_INVISIBLE in the same frame as EF_DEAD.
        if row["object_type"] == "Player"
            && matches!(old.get("entity_type").and_then(Value::as_u64), Some(1 | 10))
        {
            player_changes(&mut row, old, &updated);
        }
        if row["object_type"] == "Mover"
            && old.get("entity_type") == updated.get("entity_type")
            && world::motion(old) != world::motion(&updated)
        {
            row["motion_change"] = world::motion(&updated).into();
        }
        if row["object_type"] == "Event" && old.get("entity_type") == updated.get("entity_type")
            || changes.contains_key("event")
                && old.get("event") == updated.get("event")
                && old.get("event_counter") == updated.get("event_counter")
        {
            row["event_repeated"] = true.into();
        }
    }
    if (changes
        .get("event")
        .is_some_and(|e| e == "FIRE_WEAPON" || e == "MISSILE_HIT")
        || row["object_type"] == "Event")
        && !changes.contains_key("weapon")
        && let Some(weapon) = updated.get("weapon")
    {
        row["weapon"] = weapon.clone();
    }
    if row["object_type"] == "Player" && changes.get("event").is_some_and(|e| e == "FIRE_WEAPON") {
        player::summary(&mut row, &updated, false);
    }
    append_fields(d, &mut row, Some(&updated), changes);
    snapshot.entities.insert(id, updated);
    Ok(row)
}

// EV_ITEM_PICKUP carries a model index, not an entity number. Attribute it
// only to a unique matching removal in the same frame and within reach.
fn match_pickups(rows: &mut [Value], previous: &Snapshot, current: &Snapshot) {
    let mut matches = Vec::new();
    let mut claims = std::collections::BTreeMap::new();
    for (index, row) in rows.iter().enumerate() {
        if row["object_type"] != "Player"
            || row["event_repeated"] == true
            || row["event"] != "ITEM_PICKUP"
        {
            continue;
        }
        let Some(id) = row["entity_id"].as_u64() else {
            continue;
        };
        let Some(actor) = current.entities.get(&(id as u16)) else {
            continue;
        };
        let Some(model) = actor.get("event_parameter") else {
            continue;
        };
        let [x, y, z] = world::position(actor);
        let candidates = rows
            .iter()
            .enumerate()
            .filter_map(|(removed_index, removed)| {
                if removed["object_type"] != "Item" || removed["visibility"] != "LEFT_VIEW" {
                    return None;
                }
                let id = removed["entity_id"].as_u64()? as u16;
                let item = previous.entities.get(&id)?;
                if item.get("model_index") != Some(model)
                    || item.get("trajectory").is_some_and(|t| t != "STATIONARY")
                {
                    return None;
                }
                // BG_PlayerTouchesItem uses an asymmetric box on the X axis.
                let [ix, iy, iz] = world::position(item);
                ((-50.0..=44.0).contains(&(x - ix))
                    && (y - iy).abs() <= 36.0
                    && (z - iz).abs() <= 36.0)
                    .then_some((removed_index, id))
            });
        // An ambiguous player still rules out every item they could have taken.
        let mut possible = candidates.inspect(|(_, id)| *claims.entry(*id).or_insert(0) += 1);
        if let Some((removed, id)) = possible.next()
            && possible.count() == 0
        {
            matches.push((index, removed, id));
        }
    }
    for (index, removed, id) in matches {
        if claims[&id] == 1 {
            rows[index]["matched_item_id"] = id.into();
            if let Some(text) = rows[removed].get("description") {
                rows[index]["item_description"] = text.clone();
            }
        }
    }
}

fn player_changes(row: &mut Value, old: &Fields, current: &Fields) {
    let dead = |fields: &Fields| fields.get("dead").and_then(Value::as_bool).unwrap_or(false);
    if dead(old) != dead(current) {
        row["life_change"] = if dead(current) { "DIED" } else { "RESPAWNED" }.into();
    }
    if dead(old) || dead(current) {
        return;
    }
    let movement = player::movement(current);
    if movement != player::movement(old) {
        row["movement_change"] = movement.into();
    }
    if old.get("powerups") != current.get("powerups")
        || old.get("powerup_until_ms") != current.get("powerup_until_ms")
    {
        let effects = player::effects(current);
        if player::effects(old) != effects {
            row["effects_change"] = effects.into();
        }
    }
    if let (Some(before), Some(after)) = (old.get("weapon"), current.get("weapon"))
        && before != after
    {
        row["previous_weapon"] = before.clone();
    }
}

// Player state keeps two predictable event slots. The sequence identifies
// fresh entries even when the same slot and parameter are reused verbatim.
fn player_events(row: &mut Value, old: &Fields, fields: &Fields) {
    let mut events = Vec::new();
    let mut append = |key: &str, parameter: &str, trigger: &str| {
        let Some(event) = fields
            .get(key)
            .and_then(Value::as_str)
            .filter(|e| *e != "NONE")
        else {
            return;
        };
        let mut detail = json!({"event": event, "source": trigger});
        if matches!(event, "ITEM_PICKUP" | "GLOBAL_ITEM_PICKUP")
            && let Some(item) = fields
                .get(parameter)
                .and_then(Value::as_u64)
                .filter(|&v| v > 0)
        {
            detail["item_name"] = items::name(item as usize).into();
        }
        if event == "PAIN" {
            detail["remaining_health"] = fields.get(parameter).cloned().unwrap_or(0.into());
        }
        if event == "FIRE_WEAPON"
            && let Some(weapon) = fields.get("weapon")
        {
            detail["weapon"] = weapon.clone();
        }
        events.push(detail);
    };
    if row.get("external_event").is_some()
        && (fields.get("external_event") != old.get("external_event")
            || fields.get("external_event_counter") != old.get("external_event_counter"))
    {
        append(
            "external_event",
            "external_event_parameter",
            "external_event",
        );
    }
    if let Some(sequence) = row["event_sequence"].as_u64() {
        let seq = sequence as u16;
        let before = old
            .get("event_sequence")
            .and_then(Value::as_u64)
            .unwrap_or(0) as u16;
        for back in (1..=seq.wrapping_sub(before).min(2)).rev() {
            let (key, parameter) = if seq.wrapping_sub(back) & 1 == 0 {
                ("event_0", "event_parameter_0")
            } else {
                ("event_1", "event_parameter_1")
            };
            append(
                key,
                parameter,
                if row.get(key).is_some() {
                    key
                } else {
                    "event_sequence"
                },
            );
        }
    }
    if let Some(last_shot) = events
        .iter_mut()
        .rev()
        .find(|e| e["event"] == "FIRE_WEAPON")
    {
        // Both event slots share a single end-of-snapshot ammo count.
        player::summary(row, fields, true);
        if let Some(ammo) = row.get("ammo_left") {
            last_shot["ammo_left"] = ammo.clone();
        }
    }
    if !events.is_empty() {
        row["new_events"] = events.into();
    }
}

fn unresolved(d: &mut Decoder, id: u16) -> Result<Value> {
    // Without the base we can still inspect the wire fields, but cannot tell
    // whether an entity appeared or changed, or infer its model from a baseline.
    let mut row = json!({"entity_id": id});
    if let Some(fields) = delta::entity(d)? {
        append_fields(d, &mut row, None, fields);
    } else {
        row["change"] = "REMOVE".into();
    }
    Ok(row)
}

pub fn snapshot(d: &mut Decoder, session: &mut Session) -> Result<Value> {
    let sequence = session.incoming;
    let time = d.number("server_time_ms", 32)?;
    session.server_time = time;
    let distance = d.number("delta_distance", 8)?;
    let flags_start = d.input.decoded.bit;
    let flags = d.number("flags", 8)?;
    let len = d.number("area_mask_bytes", 8)? as usize;
    ensure!(len <= 32, "Invalid OpenArena area mask length {len}");
    let areas = d.bytes("area_mask", len)?;
    let mut data = json!({
        "server_time_ms": time,
        "delta_distance": distance,
        "flags": labels::mask(flags, &["RATE_DELAYED", "NOT_ACTIVE", "SERVER_COUNT"]),
        "area_mask_bytes": len,
        "area_mask": areas,
    });
    let base = if distance == 0 {
        None
    } else {
        // Delta distance counts netchan sequences, including non-snapshot messages.
        let number = sequence.wrapping_sub(distance);
        data["base_sequence"] = number.into();
        session
            .snapshots
            .iter()
            .find(|frame| frame.sequence == number)
    };
    let missing_base = distance != 0 && base.is_none();
    if flags & NOT_ACTIVE != 0 {
        data["active"] = false.into();
        let bit = flags_start + NOT_ACTIVE.trailing_zeros() as usize;
        d.mark("active", bit..bit + 1);
    }
    let last_frame = session.snapshots.back().map(Arc::as_ref);
    let mut snapshot = Snapshot {
        sequence,
        player: base.map(|frame| frame.player.clone()).unwrap_or_default(),
        entities: base.map(|frame| frame.entities.clone()).unwrap_or_default(),
    };
    let empty = GameState::default();
    let game = session.game.as_deref().unwrap_or(&empty);
    let player = d.field("player", |d| {
        delta::player(d, game.baseq3(session.config.game.protocol))
    })?;
    delta::update(&mut snapshot.player, &player);
    let followed = world::followed_id(&snapshot.player);
    let id = followed.unwrap_or(game.client_id);
    let mut player_data = if !missing_base && session.game.is_some() {
        game.entity_details(id, &snapshot.player, true)
    } else {
        json!({})
    };
    player_data.as_object_mut().unwrap().extend(player);
    // In a delta the slot usually comes from the session or the previous
    // player state. Map it only if this snapshot actually sent clientNum.
    if player_data.get("entity_id").is_some()
        && player_data["client_id"].as_u64() == Some(u64::from(id))
    {
        d.scope("player", |d| d.alias("client_id", "entity_id"));
    }
    if !missing_base && let Some(last) = last_frame {
        // An event sequence belongs to one player. On a camera switch both
        // slots can still contain events from before we started following.
        if world::followed_id(&last.player) == followed {
            player_changes(&mut player_data, &last.player, &snapshot.player);
            player_events(&mut player_data, &last.player, &snapshot.player);
        } else {
            player_data["camera_change"] =
                if followed.is_some() { "FOLLOW" } else { "FREE" }.into();
        }
    }

    let mut changes = Vec::new();
    let mut last = None;
    d.field("entities", |d| {
        loop {
            // The end marker occupies the same ten-bit slot as an entity ID.
            if d.input.peek_bits(10)? == u32::from(END) {
                break;
            }
            let index = changes.len().to_string();
            changes.push(d.field(&index, |d| {
                let id = d.number("entity_id", 10)? as u16;
                ensure!(
                    id < WORLD && last.is_none_or(|n| id > n),
                    "Invalid snapshot entity order"
                );
                last = Some(id);
                if missing_base {
                    unresolved(d, id)
                } else {
                    entity(d, game, &mut snapshot, last_frame, id)
                }
            })?);
        }
        Ok(())
    })?;
    if !missing_base && let Some(last) = last_frame {
        match_pickups(&mut changes, last, &snapshot);
    }
    if !missing_base {
        // A supporting mover can occur later than the player in entity order.
        let mut ground = |path: &str, row: &mut Value| {
            if let Some(id) = row.get("ground_entity_id") {
                row["ground"] = player::ground(id, game, &snapshot).into();
                d.scope(path, |d| d.alias("ground_entity_id", "ground"));
            }
        };
        ground("player", &mut player_data);
        for (i, row) in changes.iter_mut().enumerate() {
            if row.get("ground_entity_id").is_some() {
                ground(&format!("entities/{i}"), row);
            }
        }
        d.scope("player", |d| {
            if player_data.get("health").is_some() {
                d.alias("stats/health", "health");
                d.alias("stats/armor", "armor");
                if let Some(weapon) = player_data["weapon"]
                    .as_str()
                    .filter(|_| player_data.get("ammo_left").is_some())
                {
                    d.alias(
                        &format!("ammo/{}", weapon.to_ascii_lowercase()),
                        "ammo_left",
                    );
                }
            }
        });
    }
    let marker = d.number("entities_end", 10)?;
    if missing_base {
        // A lost base cannot be replaced with a baseline. Request a full update.
        data["missing_base"] = true.into();
    } else if flags & NOT_ACTIVE == 0 && session.game.is_some() {
        session.triggers.observe(
            game,
            &snapshot,
            last_frame,
            time,
            &mut player_data,
            &mut changes,
        );
        // Unchanged entities share their stored fields.
        if session.snapshots.len() == PACKET_BACKUP {
            session.snapshots.pop_front();
        }
        session.snapshots.push_back(Arc::new(snapshot));
    }
    data["player"] = player_data;
    data["entities"] = changes.into();
    data["entities_end"] = format!("ENTITYNUM_NONE ({marker})").into();
    Ok(data)
}

use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

use super::PLUGIN_LABEL;
use crate::client::SharedContext;
use crate::client::prelude::*;

// Players have a connection-wide Int32 ID. A TNObject has a channel-local
// 24-bit UID. Even a player prefab has both and must resolve to one row.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Key {
    Player(i32),
    Entity(u32),
    Zone(i32),
}

impl Key {
    fn number(self) -> u32 {
        match self {
            Self::Player(id) | Self::Zone(id) => id as u32,
            Self::Entity(uid) => uid,
        }
    }
}

#[derive(Default)]
pub(super) struct World {
    pub local: Option<i32>,
    pub captain: Option<String>,
    pub seed: Option<i32>,
    pub server_ships: Option<bool>,
    pub map_ships: Option<bool>,
    pub spawn: super::avatar::Spawn,
    pub channel: Option<i32>,
    pub host: Option<i32>,
    // Grid coordinates are scoped to one saved world, across channel changes.
    pub grid: HashMap<i32, (i32, i32)>,
    loaded: bool,
    // TNManager.Create("Prefabs/Player", false) attaches a TNObject to
    // the existing TNet player. Object destruction need not log them out.
    pub avatars: HashMap<u32, i32>,
    cards: BTreeMap<Key, Value>,
    generation: u32,
}

impl World {
    pub fn reset(&mut self) {
        self.leave();
        self.local = None;
        self.captain = None;
        self.seed = None;
        self.server_ships = None;
        self.map_ships = None;
        self.grid.clear();
    }

    pub fn leave(&mut self) {
        self.spawn = Default::default();
        self.channel = None;
        self.host = None;
        self.loaded = false;
        self.cards.clear();
        self.avatars.clear();
    }

    pub fn enter(&mut self, channel: i32) {
        self.leave();
        self.channel = Some(channel);
    }

    pub fn load_level(&mut self, row: &mut Value) {
        if self.loaded {
            self.spawn = Default::default();
            // GameServer.ProcessChannelPacket calls Channel.Reset on a
            // reload, even for the same scene. The player roster survives,
            // but objectCounter restarts and the previous UIDs are invalid.
            self.avatars.clear();
            self.cards.retain(|key, card| {
                if !matches!(key, Key::Player(_)) {
                    return false;
                }
                if let Some(fields) = card.as_object_mut() {
                    fields.retain(|key, _| {
                        matches!(
                            key.as_str(),
                            "object_id"
                                | "kind"
                                | "name"
                                | "nickname"
                                | "player_id"
                                | "observer"
                                | "ship"
                                | "anon"
                        )
                    });
                }
                true
            });
        }
        self.loaded = true;
        self.current_zone(row);
    }

    pub fn detach_avatar(&mut self, uid: u32) -> Option<i32> {
        let player = self.avatars.remove(&uid)?;
        if let Some(card) = self
            .cards
            .get_mut(&Key::Player(player))
            .and_then(Value::as_object_mut)
        {
            card.remove("uid");
            card.remove("prefab");
        }
        Some(player)
    }

    pub fn key(&self, uid: u32) -> Key {
        self.avatars
            .get(&uid)
            .copied()
            .map(Key::Player)
            .unwrap_or(Key::Entity(uid))
    }

    pub fn name(&self, key: Key) -> Option<&str> {
        self.cards.get(&key)?["name"].as_str()
    }

    pub fn card(&self, key: Key) -> Option<&Value> {
        self.cards.get(&key)
    }

    pub fn entities(&self, kind: &'static str) -> impl Iterator<Item = &Value> {
        self.cards.iter().filter_map(move |(key, card)| {
            (matches!(key, Key::Entity(_)) && card["kind"] == kind).then_some(card)
        })
    }

    pub fn kind(&self, key: Key) -> Option<&'static str> {
        kind(self.cards.get(&key)?)
    }

    pub fn reference(&self, key: Key, row: &mut Value) -> bool {
        let Some(card) = self.cards.get(&key) else {
            return false;
        };
        for field in ["object_id", "kind", "name"] {
            row[field] = card[field].clone();
        }
        true
    }

    pub fn participant(&self, key: Key, row: &mut Value) {
        let mut other = json!({});
        if self.reference(key, &mut other) {
            if row.get("participants").is_none() {
                row["participants"] = json!([]);
            }
            if let Some(list) = row["participants"].as_array_mut() {
                list.push(other);
            }
        }
    }

    // The local generation distinguishes reused UIDs, including a reconnect
    // to the same saved channel. The low word keeps the original wire ID.
    pub fn update(&mut self, key: Key, kind: &'static str, name: String, row: &mut Value) {
        let card = self.cards.entry(key).or_insert_with(|| {
            self.generation = self.generation.wrapping_add(1);
            let id = (u64::from(self.generation) << 32) | u64::from(key.number());
            row["change"] = "appeared".into();
            json!({"object_id":id, "kind":kind})
        });
        row["object_id"] = card["object_id"].clone();
        row["kind"] = kind.into();
        row["name"] = name.into();
        // Keep only the object's state. Packet routes and event participants
        // refer to this sample and would be stale on subsequent updates.
        if let (Some(fields), Some(values)) = (card.as_object_mut(), row.as_object()) {
            for (key, value) in values {
                if key == "uid" && kind == "Zone" {
                    continue;
                }
                if !matches!(
                    key.as_str(),
                    "position"
                        | "participants"
                        | "change"
                        | "observer_changed"
                        | "opcode_meaning"
                        | "method"
                        | "function_id"
                        | "argument_count"
                        | "sender_id"
                        | "recipient"
                        | "target_id"
                        | "creator_id"
                        | "players"
                        | "channels"
                        | "source_id"
                        | "call_id"
                        | "arguments"
                        | "data"
                        | "zones"
                        | "action"
                ) {
                    fields.insert(key.clone(), value.clone());
                }
            }
        }
    }

    pub fn player(&mut self, id: i32, row: &mut Value) {
        let key = Key::Player(id);
        if self.local == Some(id) {
            row["local"] = true.into();
            if !row["observer"].is_boolean() {
                row["observer"] = (self.captain.is_none()
                    || self.spawn == super::avatar::Spawn::Spectating)
                    .into();
            }
            if let Some(name) = &self.captain {
                if !row["nickname"].is_string() && self.name(key).is_none() {
                    row["nickname"] = name.clone().into();
                }
                if row["observer"] == false && !row["ship"].is_string() {
                    row["ship"] = "Sloop".into();
                }
            }
        }
        let previous = self.name(key);
        let name = row["nickname"]
            .as_str()
            .filter(|n| !n.trim().is_empty())
            .or(previous)
            .map(str::to_owned)
            .unwrap_or_else(|| {
                if let Some(ship) = row["ship"].as_str().filter(|s| !s.is_empty()) {
                    format!("{ship} pilot #{id}")
                } else if row["observer"] == true {
                    format!("Spectator #{id}")
                } else {
                    format!("Player #{id}")
                }
            });
        let identified = previous != Some(name.as_str());
        row["player_id"] = id.into();
        if let Some(before) = self
            .cards
            .get(&key)
            .and_then(|card| card["observer"].as_bool())
            && let Some(after) = row["observer"].as_bool()
            && before != after
        {
            row["observer_changed"] = true.into();
        }
        self.update(key, "Player", name.clone(), row);
        // RCC 22 names a ship after its owner. A rename or late roster
        // must not replace the ship's identity or erase its movement history.
        if !identified {
            return;
        }
        for card in self.cards.values_mut() {
            if card["owner_id"] == id && card["kind"] == "Ship" && card["uses_captain_name"] == true
            {
                card["name"] = name.clone().into();
                card["unit_name"] = name.clone().into();
            }
        }
    }

    pub fn spectate(&mut self, local: i32) {
        self.spawn = super::avatar::Spawn::Spectating;
        // WWServer forwards SyncPlayerData only to the other players.
        // An avatar may already be visible when the host changes the rules.
        if let Some(card) = self
            .cards
            .get_mut(&Key::Player(local))
            .and_then(Value::as_object_mut)
        {
            card.insert("observer".into(), true.into());
            card.remove("ship");
        }
    }

    pub fn zone(&mut self, id: i32, row: &mut Value) {
        let key = Key::Zone(id);
        let name = if id == 10000 {
            "World map".to_owned()
        } else if let Some(&(x, y)) = self.grid.get(&id) {
            row["grid_x"] = x.into();
            row["grid_y"] = y.into();
            format!("Zone ({x}, {y}) #{id}")
        } else if let Some(level) = row["level"].as_str().filter(|s| !s.is_empty()) {
            format!("{level} #{id}")
        } else {
            self.name(key)
                .map(str::to_owned)
                .unwrap_or_else(|| format!("Zone #{id}"))
        };
        row["channel_id"] = id.into();
        self.update(key, "Zone", name, row);
    }

    pub fn current_zone(&mut self, row: &mut Value) {
        if let Some(id) = self.channel {
            self.zone(id, row);
        }
    }

    pub fn remove(&mut self, key: Key, row: &mut Value, destroyed: bool) {
        if self.reference(key, row) {
            self.cards.remove(&key);
            row["change"] = if destroyed { "destroyed" } else { "left" }.into();
        }
        if let Key::Player(id) = key {
            self.avatars.retain(|_, owner| *owner != id);
        }
    }
}

// Freeze IDs and labels at receipt for both packet filters and Activity.
// The observer must see every sample in a burst, including a removal.
pub(super) async fn record(
    packet: &mut Packet,
    context: SharedContext,
    apply: impl FnOnce(&mut World, &mut Value),
) -> anyhow::Result<Vec<HandlerOutput>> {
    let mut row: Value = serde_json::from_str(&packet.content.json)?;
    {
        let mut ctx = context.write().await;
        apply(ctx.entry::<World>().or_default(), &mut row);
        crate::client::plugin::notify_observer(PLUGIN_LABEL, &ctx);
    }
    packet.set_json(serialize_packet_json(&row)?);
    Ok(vec![])
}

pub(super) fn kind(row: &Value) -> Option<&'static str> {
    Some(match row["kind"].as_str()? {
        "Player" => "Player",
        "Ship" => "Ship",
        "Town" => "Town",
        "Building" => "Building",
        "Zone" => "Zone",
        "Unit" => "Unit",
        "Effect" => "Effect",
        "Prefab" => "Prefab",
        _ => return None,
    })
}

pub(super) fn source() -> ObjectSource {
    ObjectSource {
        list: |ctx| {
            let Some(world) = ctx.get::<World>() else {
                return vec![];
            };
            world
                .cards
                .values()
                .filter_map(|row| {
                    let position = row["x"].as_f64().zip(row["z"].as_f64()).map(|(x, z)| {
                        [
                            x as f32,
                            row["y"].as_f64().unwrap_or_default() as f32,
                            z as f32,
                        ]
                    });
                    Some(ObjectRow {
                        id: row["object_id"].as_u64()?,
                        kind: kind(row)?,
                        name: row["name"].as_str()?.to_owned(),
                        position,
                    })
                })
                .collect()
        },
        inspect: |ctx, id| {
            ctx.get::<World>()?
                .cards
                .values()
                .find(|row| row["object_id"] == id)
                .cloned()
        },
        is_id: |key, _| key == "object_id",
        type_label: |key, value| (key == "kind").then_some(value),
    }
}

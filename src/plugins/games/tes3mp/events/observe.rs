use crate::client::{SharedContext, prelude::*};
use async_trait::async_trait;
use serde_json::{Value, json};
use std::collections::HashSet;

use super::super::{PLUGIN_LABEL, network::Live, opcodes::Opcode as Op};
use super::types::{Cell, Entry, Reference, Tracker};

// A local bound on resident inspection state, independent of maxActors and
// maxObjects (the server limits for individual batches).
const MAX_TRACKED: usize = 32_768;

fn kind(op: u8) -> &'static str {
    match op {
        Op::ID_ACTOR_LIST..=Op::ID_ACTOR_STATS_DYNAMIC
        | Op::ID_ACTOR_SPELLS_ACTIVE
        | Op::ID_OBJECT_SPAWN
        | Op::ID_OBJECT_DIALOGUE_CHOICE
        | Op::ID_OBJECT_MISCELLANEOUS
        | Op::ID_OBJECT_RESTOCK => "Actor",
        Op::ID_DOOR_DESTINATION | Op::ID_DOOR_STATE => "Door",
        Op::ID_CONTAINER => "Container",
        _ => "Reference",
    }
}

impl Tracker {
    fn learn_names(&mut self, root: &Value) -> bool {
        // PacketRecordDynamic can arrive before or after an instance list.
        // Use only server-supplied names, so a replay needs no local ESMs.
        let Some(records) = root["records"].as_array() else {
            return false;
        };
        let mut changed = false;
        for record in records {
            let Some(id) = record["id"].as_str().filter(|s| !s.is_empty()) else {
                continue;
            };
            let name = if record["overrides"]["name"] == false {
                record["base_id"]
                    .as_str()
                    .and_then(|base| self.names.get(&base.to_lowercase()))
                    .cloned()
            } else {
                record["name"]
                    .as_str()
                    .filter(|s| !s.is_empty() && s.len() <= 256)
                    .map(str::to_owned)
            };
            let id = id.to_lowercase();
            if let Some(name) = name {
                if self.names.len() < MAX_TRACKED || self.names.contains_key(&id) {
                    self.names.insert(id, name);
                    changed = true;
                }
            } else if record.get("name").is_some() {
                changed |= self.names.remove(&id).is_some();
            }
        }
        if changed {
            for entry in self.entries.values_mut().filter(|e| e.key.is_some()) {
                Self::resolve_name(&self.names, entry);
            }
        }
        changed
    }

    fn resolve_name(names: &std::collections::HashMap<String, String>, entry: &mut Entry) {
        if let Some(name) = entry.fields["ref_id"]
            .as_str()
            .and_then(|id| names.get(&id.to_lowercase()))
        {
            entry.fields["record_name"] = name.as_str().into();
        } else {
            entry.fields.as_object_mut().unwrap().remove("record_name");
        }
    }

    fn remove(&mut self, id: u64) -> Option<Entry> {
        let entry = self.entries.remove(&id)?;
        if let Some(key) = &entry.key {
            self.refs.remove(key);
        }
        Some(entry)
    }

    fn clear_cell(&mut self, cell: &Value, keep: Option<&HashSet<Reference>>) -> Vec<Value> {
        let Some(cell) = Cell::from(cell) else {
            return vec![];
        };
        let stale = self
            .entries
            .iter()
            .filter_map(|(&id, entry)| {
                let key = entry.key.as_ref()?;
                if key.cell != cell {
                    return None;
                }
                if let Some(keep) = keep
                    && (entry.kind != "Actor" || keep.contains(key))
                {
                    return None;
                }
                Some(id)
            })
            .collect::<Vec<_>>();
        stale
            .into_iter()
            .filter_map(|id| {
                let entry = self.remove(id)?;
                let mut row = json!({});
                entry.describe(id, &mut row);
                Some(row)
            })
            .collect()
    }

    fn allocate(&mut self, key: &Reference) -> u64 {
        // TES3MP 0.8.1 CrabNet GUIDs fit in 53 bits. References use a
        // separate, deterministic local range, in first-observed order.
        self.next += 1;
        let id = (1u64 << 63) | self.next;
        self.refs.insert(key.clone(), id);
        id
    }

    fn participants(&self, v: &mut Value, cell: &Value) {
        for role in ["target", "killer", "activator", "attacker", "master"] {
            let Some(target) = v.get_mut(role) else {
                continue;
            };
            self.describe_target(target, cell);
        }
        if let Some(spells) = v.get_mut("spells").and_then(Value::as_array_mut) {
            for spell in spells {
                if let Some(caster) = spell.get_mut("caster") {
                    self.describe_target(caster, cell);
                }
            }
        }
        if let Some(allies) = v.get_mut("allies").and_then(Value::as_array_mut) {
            for ally in allies {
                self.describe_target(ally, cell);
            }
        }
    }

    fn describe_target(&self, target: &mut Value, cell: &Value) {
        // A target can be out of view. Refer to a known entry or player
        // GUID without inventing a visible object for a failed attack.
        let id = target["guid"]
            .as_u64()
            .or_else(|| self.refs.get(&Reference::from(cell, target)?).copied());
        if let Some(id) = id {
            if let Some(entry) = self.entries.get(&id) {
                entry.describe(id, target);
            } else if target.get("guid").is_some() {
                target["object_id"] = id.into();
                target["object_type"] = "Player".into();
            }
        }
    }

    fn player(&mut self, op: u8, v: &mut Value) -> bool {
        let Some(id) = v["guid"].as_u64().filter(|id| *id != u64::MAX) else {
            return false;
        };
        if op == Op::ID_USER_DISCONNECTED {
            if let Some(old) = self.remove(id) {
                old.describe(id, v);
            } else {
                v["object_id"] = id.into();
                v["object_type"] = "Player".into();
            }
            v["transition"] = "left".into();
            return true;
        }
        if self.entries.len() >= MAX_TRACKED && !self.entries.contains_key(&id) {
            return false;
        }
        if let Some(old) = self.entries.get(&id) {
            self.participants(v, &old.fields["cell"]);
        } else {
            self.participants(v, &Value::Null);
            v["transition"] = "appeared".into();
        }
        let entry = self
            .entries
            .entry(id)
            .or_insert_with(|| Entry::new("Player", None));
        entry.update(op, v);
        entry.describe(id, v);
        true
    }

    fn reference(&mut self, op: u8, cell: &Value, v: &mut Value, remove: bool) -> bool {
        if v["player"] == true {
            return self.player(op, v);
        }
        self.participants(v, cell);
        let Some(mut key) = Reference::from(cell, v) else {
            return false;
        };
        let existing = self.refs.get(&key).copied();
        if remove {
            if let Some(id) = existing
                && let Some(old) = self.remove(id)
            {
                old.describe(id, v);
            }
            v["transition"] = if op == Op::ID_OBJECT_DELETE {
                "destroyed"
            } else {
                "left"
            }
            .into();
            return existing.is_some();
        }
        if existing.is_none() && self.entries.len() >= MAX_TRACKED {
            return false;
        }
        let id = existing.unwrap_or_else(|| self.allocate(&key));
        let mut destination = cell;
        if op == Op::ID_ACTOR_CELL_CHANGE
            && let Some(new_cell) = Cell::from(&v["new_cell"])
        {
            // Only an explicit move transfers identity across cell keys.
            // Retain the ID used by pins, history and previous activities.
            self.refs.remove(&key);
            key.cell = new_cell;
            if let Some(stale) = self.refs.get(&key).copied() {
                self.remove(stale);
            }
            self.refs.insert(key.clone(), id);
            destination = &v["new_cell"];
        }
        let ty = kind(op);
        let entry = self
            .entries
            .entry(id)
            .or_insert_with(|| Entry::new(ty, None));
        if entry.kind == "Reference" || ty == "Actor" {
            entry.kind = ty;
        }
        entry.key = Some(key);
        entry.fields["cell"] = destination.clone();
        entry.update(op, v);
        if v.get("ref_id").is_some() {
            Self::resolve_name(&self.names, entry);
        }
        entry.describe(id, v);
        if existing.is_none() {
            v["transition"] = "appeared".into();
        }
        true
    }

    fn apply(&mut self, op: u8, value: &mut Value) -> bool {
        if value["request"] == true {
            return false;
        }
        match op {
            Op::ID_SYSTEM_HANDSHAKE => {
                self.observer = value["guid"].as_u64();
                return false;
            }
            Op::ID_RECORD_DYNAMIC => return self.learn_names(value),
            Op::ID_CELL_RESET | Op::ID_PLAYER_CELL_STATE => {
                // Cell state reports other players' streaming radius too.
                // Only an unload for our own connection evicts the cell.
                if op == Op::ID_CELL_RESET || self.observer == value["guid"].as_u64() {
                    for row in value["cells"].as_array_mut().into_iter().flatten() {
                        if op == Op::ID_CELL_RESET || row["action"] == 1 {
                            let removed = self.clear_cell(&row["cell"], None);
                            if !removed.is_empty() {
                                row["removed"] = removed.into();
                            }
                        }
                    }
                }
                return op == Op::ID_CELL_RESET || self.player(op, value);
            }
            Op::ID_WORLD_KILL_COUNT
            | Op::ID_WORLD_REGION_AUTHORITY
            | Op::ID_PLAYER_BEHAVIOR
            | Op::ID_PLAYER_INPUT
            | Op::ID_PLAYER_REST => return false,
            Op::ID_USER_DISCONNECTED
            | Op::ID_PLAYER_BASEINFO..=Op::ID_PLAYER_TOPIC
            | Op::ID_PLAYER_ITEM_USE..=Op::ID_PLAYER_ALLY
            | Op::ID_PLAYER_COOLDOWNS => return self.player(op, value),
            Op::ID_ACTOR_TEST => return false,
            _ => {}
        }
        let list = if value["actors"].is_array() {
            "actors"
        } else {
            "objects"
        };
        if !value[list].is_array() || !value["cell"].is_object() {
            return false;
        }
        let cell = value["cell"].clone();
        let action = value["action"].as_u64();
        if action == Some(3) {
            return false;
        }
        let mut changed = false;
        if op == Op::ID_ACTOR_LIST && action == Some(0) {
            let keep = value[list]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|v| Reference::from(&cell, v))
                .collect();
            let removed = self.clear_cell(&cell, Some(&keep));
            if !removed.is_empty() {
                value["removed"] = removed.into();
                changed = true;
            }
        }
        let remove = op == Op::ID_OBJECT_DELETE || op == Op::ID_ACTOR_LIST && action == Some(2);
        for row in value[list].as_array_mut().unwrap() {
            changed |= self.reference(op, &cell, row, remove);
        }
        changed
    }
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        ctx: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let op = u8::try_from(&packet.metadata.opcode)?;
        // Ignore reserved opcode slots and messages rejected by a decoder.
        if packet.content.json.is_empty() {
            return Ok(vec![]);
        }
        let mut value: Value = serde_json::from_str(&packet.content.json)?;
        let mut ctx = ctx.write().await;
        if let Some(tracker) = ctx.get_mut::<Tracker>()
            && tracker.apply(op, &mut value)
        {
            packet.set_json(value.to_string());
            // Capture pinned fields while the observed delta is still current.
            notify_observer(PLUGIN_LABEL, &ctx);
        }
        if matches!(op, Op::ID_GAME_SETTINGS | Op::ID_PLAYER_BASEINFO)
            && let Some(live) = ctx.get_mut::<Live>()
            && live.joined
            && !live.ready
        {
            live.ready = true;
            return Ok(vec![HandlerOutput::Requests(vec![Request::Ready])]);
        }
        Ok(vec![])
    }
}

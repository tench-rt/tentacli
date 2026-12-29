use super::super::opcodes::Opcode as Op;
use crate::client::prelude::*;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub(super) enum Cell {
    Interior(String),
    Exterior(i64, i64),
}

impl Cell {
    pub fn from(v: &Value) -> Option<Self> {
        if v["interior"].as_bool()? {
            Some(Self::Interior(v["name"].as_str()?.to_lowercase()))
        } else {
            Some(Self::Exterior(
                v["data"]["x"].as_i64()?,
                v["data"]["y"].as_i64()?,
            ))
        }
    }
}

pub(in super::super) fn cell_label(value: &Value) -> Option<String> {
    let name = value["name"].as_str().unwrap_or_default();
    match Cell::from(value)? {
        Cell::Interior(_) => Some(name.into()),
        Cell::Exterior(x, y) if name.is_empty() => Some(format!("[{x}, {y}]")),
        Cell::Exterior(x, y) => Some(format!("{name} [{x}, {y}]")),
    }
}

pub(in super::super) fn position(v: &Value) -> Option<[f32; 3]> {
    Some([
        v["x"].as_f64()? as f32,
        v["y"].as_f64()? as f32,
        v["z"].as_f64()? as f32,
    ])
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub(super) struct Reference {
    pub cell: Cell,
    number: u64,
    multiplayer: u64,
    base: Option<String>,
}

impl Reference {
    pub fn from(cell: &Value, v: &Value) -> Option<Self> {
        let number = v["ref_num"].as_u64()?;
        let multiplayer = v["mp_num"].as_u64()?;
        // Never join two cells on refNum alone. Objects with neither
        // number are addressable by base record at best.
        let base = if number == 0 && multiplayer == 0 {
            Some(
                v["ref_id"]
                    .as_str()
                    .filter(|s| !s.is_empty())?
                    .to_lowercase(),
            )
        } else {
            None
        };
        Some(Self {
            cell: Cell::from(cell)?,
            number,
            multiplayer,
            base,
        })
    }
}

pub(super) struct Entry {
    pub kind: &'static str,
    pub fields: Value,
    pub key: Option<Reference>,
}

impl Entry {
    pub fn new(kind: &'static str, key: Option<Reference>) -> Self {
        Self {
            kind,
            fields: json!({}),
            key,
        }
    }

    pub fn name(&self, id: u64) -> String {
        let v = &self.fields;
        let cell = cell_label(&v["cell"]);
        for key in ["name", "record_name", "ref_id", "creature", "model"] {
            if let Some(name) = v[key].as_str().filter(|s| !s.trim().is_empty()) {
                return match &cell {
                    Some(cell) if self.key.is_some() => format!("{name} · {cell}"),
                    _ => name.into(),
                };
            }
        }
        let location = cell.or_else(|| {
            position(&v["position"]).map(|[x, y, z]| format!("({x:.0}, {y:.0}, {z:.0})"))
        });
        let identity = match &self.key {
            Some(key) if key.multiplayer != 0 => format!("mp {}", key.multiplayer),
            Some(key) => format!("ref {}", key.number),
            None => format!("GUID {id}"),
        };
        match location {
            Some(where_) => format!("{} · {where_} · {identity}", self.kind),
            None => format!("{} · {identity}", self.kind),
        }
    }

    pub fn describe(&self, id: u64, v: &mut Value) {
        v["object_id"] = id.into();
        v["object_type"] = self.kind.into();
        v["object_name"] = self.name(id).into();
    }

    pub fn update(&mut self, opcode: u8, v: &Value) {
        let data = &mut self.fields;
        match opcode {
            Op::ID_PLAYER_CELL_CHANGE => {
                // previous_position belongs to the source, not the new cell.
                if data.get("cell").is_some() && Cell::from(&data["cell"]) != Cell::from(&v["cell"])
                {
                    data.as_object_mut().unwrap().remove("position");
                    data.as_object_mut().unwrap().remove("direction");
                }
            }
            Op::ID_PLAYER_EQUIPMENT | Op::ID_ACTOR_EQUIPMENT => {
                if data.get("equipment").is_none()
                    || v["full"] == true
                    || opcode == Op::ID_ACTOR_EQUIPMENT
                {
                    data["equipment"] = Value::Array(vec![Value::Null; 19]);
                }
                for item in v["equipment"].as_array().into_iter().flatten() {
                    let Some(slot) = item["slot"].as_u64().filter(|i| *i < 19) else {
                        continue;
                    };
                    data["equipment"][slot as usize] = if item["ref_id"] == "" {
                        Value::Null
                    } else {
                        item.clone()
                    };
                }
                return;
            }
            Op::ID_PLAYER_STATS_DYNAMIC | Op::ID_PLAYER_ATTRIBUTE | Op::ID_PLAYER_SKILL => {
                let (key, n) = match opcode {
                    Op::ID_PLAYER_ATTRIBUTE => ("attributes", 8),
                    Op::ID_PLAYER_SKILL => ("skills", 27),
                    _ => ("dynamic_stats", 3),
                };
                if v["full"] == true {
                    data[key] = v[key].clone();
                    if n == 8 {
                        data["skill_increases"] = v["skill_increases"].clone();
                    }
                } else {
                    if data.get(key).is_none() {
                        data[key] = Value::Array(vec![Value::Null; n]);
                        if n == 8 {
                            data["skill_increases"] = Value::Array(vec![Value::Null; n]);
                        }
                    }
                    for row in v[key].as_array().into_iter().flatten() {
                        let Some(i) = row["index"].as_u64().map(|i| i as usize).filter(|i| *i < n)
                        else {
                            continue;
                        };
                        data[key][i] = row["stat"].clone();
                        if n == 8 {
                            data["skill_increases"][i] = row["skill_increase"].clone();
                        }
                    }
                }
                return;
            }
            Op::ID_PLAYER_CHARCLASS
            | Op::ID_PLAYER_INVENTORY
            | Op::ID_PLAYER_ITEM_USE
            | Op::ID_PLAYER_ATTACK
            | Op::ID_ACTOR_ATTACK
            | Op::ID_ACTOR_CAST
            | Op::ID_PLAYER_CAST
            | Op::ID_PLAYER_SPELLS_ACTIVE
            | Op::ID_ACTOR_SPELLS_ACTIVE
            | Op::ID_CONTAINER
            | Op::ID_PLAYER_FACTION
            | Op::ID_PLAYER_SPELLBOOK
            | Op::ID_PLAYER_JOURNAL => {
                // An inventory or spell delta is the latest transaction,
                // not a complete list. Isolate it from the subject's own
                // name, record ID and other fields with overlapping names.
                let key = match opcode {
                    Op::ID_PLAYER_CHARCLASS => "class",
                    Op::ID_PLAYER_ITEM_USE => "last_item",
                    Op::ID_PLAYER_INVENTORY => "inventory_change",
                    Op::ID_PLAYER_ATTACK | Op::ID_ACTOR_ATTACK => "last_attack",
                    Op::ID_PLAYER_CAST | Op::ID_ACTOR_CAST => "last_cast",
                    Op::ID_PLAYER_FACTION => "faction_change",
                    Op::ID_PLAYER_SPELLBOOK => "spellbook_change",
                    Op::ID_PLAYER_JOURNAL => "journal_change",
                    Op::ID_CONTAINER => "container_change",
                    _ => "spell_change",
                };
                data[key] = v.clone();
                if opcode != Op::ID_CONTAINER {
                    return;
                }
            }
            _ => {}
        }
        if let Some(fields) = v.as_object() {
            for (key, value) in fields {
                if matches!(
                    key.as_str(),
                    "object_id"
                        | "object_name"
                        | "object_type"
                        | "new_cell"
                        | "transition"
                        | "trailing_bits"
                ) {
                    continue;
                }
                if opcode == Op::ID_CONTAINER
                    && !matches!(key.as_str(), "ref_id" | "ref_num" | "mp_num")
                {
                    continue;
                }
                if matches!(key.as_str(), "ref_id" | "name") && value == "" {
                    continue;
                }
                data[key] = value.clone();
            }
        }
    }
}

#[derive(Default)]
pub(in super::super) struct Tracker {
    pub(super) entries: BTreeMap<u64, Entry>,
    pub(super) refs: HashMap<Reference, u64>,
    pub(super) next: u64,
    pub(super) observer: Option<u64>,
    pub(super) names: HashMap<String, String>,
}

impl Tracker {
    pub(in super::super) fn source() -> ObjectSource {
        ObjectSource {
            list: |ctx| {
                ctx.get::<Self>()
                    .into_iter()
                    .flat_map(|t| t.entries.iter())
                    .map(|(&id, entry)| ObjectRow {
                        id,
                        kind: entry.kind,
                        name: entry.name(id),
                        position: position(&entry.fields["position"]),
                    })
                    .collect()
            },
            inspect: |ctx, id| {
                let entry = ctx.get::<Self>()?.entries.get(&id)?;
                let mut value = entry.fields.clone();
                // Pin::apply reads "name" from each snapshot. Packet JSON
                // instead uses "object_name" to preserve the wire's name.
                value["name"] = entry.name(id).into();
                value["object_id"] = id.into();
                value["object_type"] = entry.kind.into();
                Some(value)
            },
            // Only resolved identities are searchable. A root GUID on
            // an object list can be its recipient rather than an actor.
            is_id: |field, _| field == "object_id",
            type_label: |field, label| (field == "object_type").then_some(label),
        }
    }
}

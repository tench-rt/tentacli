use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

use crate::client::SharedContext;
use crate::client::prelude::*;

// Every slot table starts at zero. Keep the low 32 bits for the game's key,
// including all ProjectileKey bits, and distinguish slot lifetimes above it.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Key {
    Player(u8),
    Npc(u8),
    Item(u16),
    Projectile(u32),
    Chest(u16),
    Tile(i16, i16),
    Sign(u16),
    Entity(i32),
    Leashed(i32),
}

impl Key {
    fn parts(self) -> (&'static str, u64) {
        let (kind, tag, slot) = match self {
            Self::Player(n) => ("Player", 1, u32::from(n)),
            Self::Npc(n) => ("NPC", 2, u32::from(n)),
            Self::Item(n) => ("Item", 3, u32::from(n)),
            Self::Projectile(n) => ("Projectile", 4, n),
            Self::Chest(n) => ("Chest", 5, u32::from(n)),
            Self::Tile(x, y) => ("Tile", 6, (u32::from(x as u16) << 16) | u32::from(y as u16)),
            Self::Sign(n) => ("Sign", 7, u32::from(n)),
            Self::Entity(n) => ("Tile entity", 8, n as u32),
            Self::Leashed(n) => ("Leashed entity", 9, n as u32),
        };
        (kind, (tag << 48) | u64::from(slot))
    }

    fn fallback(self, row: &Value) -> String {
        match self {
            Self::Player(n) if row["x"].is_number() => {
                format!("Player at ({}, {}) · slot {n}", row["x"], row["y"])
            }
            Self::Player(n) => format!("Player in slot {n}"),
            Self::Npc(n) => format!("NPC in slot {n}"),
            Self::Item(n) if row["x"].is_number() => {
                format!("Drop at ({}, {}) · slot {n}", row["x"], row["y"])
            }
            Self::Item(n) => format!("Dropped item in slot {n}"),
            Self::Projectile(n) => format!("Projectile {} from slot {}", (n >> 8) & 1023, n & 255),
            Self::Tile(x, y) => format!("Tile at ({x}, {y})"),
            _ if row["tile_x"].is_number() => format!(
                "{} at ({}, {})",
                self.parts().0,
                row["tile_x"],
                row["tile_y"]
            ),
            _ => format!("{} in slot {}", self.parts().0, self.parts().1 as u32),
        }
    }
}

#[derive(Default)]
pub(super) struct World {
    pub identity: Option<[u8; 16]>,
    pub status: Option<super::terrain::WorldStatus>,
    epoch: u16,
    pub objects: BTreeMap<u64, Value>,
    revisions: HashMap<Key, u16>,
}

impl World {
    pub fn reset(&mut self) {
        // Keep pins on the previous lifetime when the next world or a new
        // connection reuses the same player, NPC or map coordinate.
        if self.identity.is_some() || !self.objects.is_empty() || !self.revisions.is_empty() {
            self.epoch = self.epoch.wrapping_add(1) & 0x0fff;
        }
        self.identity = None;
        self.status = None;
        self.objects.clear();
        self.revisions.clear();
    }

    pub fn id(&self, key: Key) -> u64 {
        // Local 12-bit world epoch, 4-bit table tag, 16-bit slot revision and
        // the complete 32-bit wire key. Neither counter is supplied by the game.
        (u64::from(self.epoch) << 52)
            | key.parts().1
            | (u64::from(self.revisions.get(&key).copied().unwrap_or(0)) << 32)
    }

    pub fn get(&self, key: Key) -> Option<&Value> {
        self.objects.get(&self.id(key))
    }

    pub fn name(&self, key: Key) -> Option<&str> {
        self.get(key)?["name"].as_str()
    }

    // References identify a participant without creating an object from a
    // heartbeat, an inactive slot or an out-of-view combat target.
    pub fn reference(&self, key: Key, row: &mut Value) {
        row["object_id"] = self.id(key).into();
        row["kind"] = key.parts().0.into();
        if row["name"]
            .as_str()
            .is_none_or(|name| name.trim().is_empty())
        {
            let name = self.name(key).filter(|name| {
                // A controls packet can precede SyncPlayer. Until the player
                // is identified, follow their current position in the list.
                !matches!(key, Key::Player(_))
                    || !row["x"].is_number()
                    || self.get(key).is_none_or(|old| *name != key.fallback(old))
            });
            row["name"] = name
                .map(str::to_owned)
                .unwrap_or_else(|| key.fallback(row))
                .into();
        }
    }

    pub fn participant(&self, key: Key, row: &mut Value) {
        let mut participant = json!({});
        self.reference(key, &mut participant);
        if row.get("participants").is_none() {
            row["participants"] = json!([]);
        }
        if let Some(list) = row["participants"].as_array_mut() {
            list.push(participant);
        }
    }

    pub fn update(&mut self, key: Key, row: &mut Value) {
        self.reference(key, row);
        let id = self.id(key);
        let is_new = !self.objects.contains_key(&id);
        let card = self.objects.entry(id).or_insert_with(|| json!({}));
        if let (Some(card), Some(changes)) = (card.as_object_mut(), row.as_object()) {
            for (field, value) in changes {
                if field != "participants" && field != "opcode_meaning" {
                    card.insert(field.clone(), value.clone());
                }
            }
        }
        if is_new {
            row["change"] = "appeared".into();
        }
    }

    pub fn forget(&mut self, key: Key) {
        if self.objects.remove(&self.id(key)).is_some()
            && matches!(
                key,
                Key::Player(_)
                    | Key::Npc(_)
                    | Key::Item(_)
                    | Key::Chest(_)
                    | Key::Sign(_)
                    | Key::Leashed(_)
            )
        {
            let revision = self.revisions.entry(key).or_default();
            *revision = revision.wrapping_add(1);
        }
    }

    pub fn remove(&mut self, key: Key, row: &mut Value, destroyed: bool) {
        self.reference(key, row);
        row["change"] = if destroyed { "destroyed" } else { "left" }.into();
        self.forget(key);
    }
}

// Freeze names and participant IDs at receipt. Both Activity and packet
// filters operate on these rows after the slot may already have been reused.
pub(super) async fn record(
    packet: &mut Packet,
    context: SharedContext,
    apply: impl FnOnce(&mut World, &mut Value),
) -> anyhow::Result<Vec<HandlerOutput>> {
    let mut row: Value = serde_json::from_str(&packet.content.json)?;
    {
        let mut ctx = context.write().await;
        apply(ctx.entry::<World>().or_default(), &mut row);
        // Snapshot pinned fields before a later packet can reuse the slot.
        crate::client::plugin::notify_observer(super::PLUGIN_LABEL, &ctx);
    }
    packet.set_json(serialize_packet_json(&row)?);
    Ok(vec![])
}

pub(super) fn source() -> ObjectSource {
    ObjectSource {
        list: |ctx| {
            let Some(world) = ctx.get::<World>() else {
                return vec![];
            };
            world
                .objects
                .iter()
                .filter_map(|(&id, row)| {
                    let position = row["x"]
                        .as_f64()
                        .zip(row["y"].as_f64())
                        .map(|(x, y)| [x as f32, y as f32, 0.0])
                        .or_else(|| {
                            row["tile_x"]
                                .as_f64()
                                .zip(row["tile_y"].as_f64())
                                .map(|(x, y)| [x as f32 * 16.0, y as f32 * 16.0, 0.0])
                        });
                    Some(ObjectRow {
                        id,
                        kind: kind(row)?,
                        name: row["name"].as_str()?.to_owned(),
                        position,
                    })
                })
                .collect()
        },
        inspect: |ctx, id| ctx.get::<World>()?.objects.get(&id).cloned(),
        is_id: |key, _| key == "object_id",
        type_label: |key, value| (key == "kind").then_some(value),
    }
}

pub(super) fn kind(row: &Value) -> Option<&'static str> {
    let value = row["kind"].as_str()?;
    [
        "Player",
        "NPC",
        "Item",
        "Projectile",
        "Chest",
        "Tile",
        "Sign",
        "Tile entity",
        "Leashed entity",
    ]
    .into_iter()
    .find(|&kind| kind == value)
}

use super::super::level::types::{PIXELS, TILES, region_at};
use crate::client::prelude::*;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

// The same signed UID may occur in multiple registries. A player and its
// PlayerMob, however, use the same slot number. Never use a registry type
// ID (such as the species ID) as the identity of a particular instance.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub(super) enum Key {
    Actor(i32),
    Pickup(i32),
    Projectile(i32),
    Block(i32, i32, u8),
    Tile(i32, i32),
    Gate(i32, i32),
    Region(i32, i32),
    Settlement(i32),
    Event(i32),
}

impl Key {
    fn kind(self, slots: u8) -> &'static str {
        match self {
            Self::Actor(n) if (0..i32::from(slots)).contains(&n) => "Player",
            Self::Actor(_) => "Mob",
            Self::Pickup(_) => "Pickup",
            Self::Projectile(_) => "Projectile",
            Self::Block(..) => "World object",
            Self::Tile(..) => "Tile",
            Self::Gate(..) => "Logic gate",
            Self::Region(..) => "Region",
            Self::Settlement(_) => "Settlement",
            Self::Event(_) => "Level event",
        }
    }

    fn label(self, kind: &str) -> String {
        match self {
            Self::Actor(n) if kind == "Player" => format!("Player in slot {n}"),
            Self::Actor(n)
            | Self::Pickup(n)
            | Self::Projectile(n)
            | Self::Settlement(n)
            | Self::Event(n) => format!("{kind} #{n}"),
            Self::Block(x, y, layer) => format!("Layer {layer} at ({x}, {y})"),
            Self::Tile(x, y) | Self::Gate(x, y) | Self::Region(x, y) => {
                format!("{kind} ({x}, {y})")
            }
        }
    }

    pub(super) fn cell(self) -> Option<(i32, i32)> {
        match self {
            Self::Block(x, y, _) | Self::Tile(x, y) | Self::Gate(x, y) => Some((x, y)),
            _ => None,
        }
    }
}

pub(super) struct Entry {
    pub key: Key,
    pub row: ObjectRow,
    pub state: Value,
    pub expires_at: Option<i64>,
}

impl Entry {
    pub fn region(&self) -> Option<(i32, i32)> {
        if let Key::Region(x, y) = self.key {
            return Some((x, y));
        }
        if let Some((x, y)) = self.key.cell() {
            return Some((x.div_euclid(TILES), y.div_euclid(TILES)));
        }
        region_at(&self.state["position"])
    }

    pub fn describe(&self, v: &mut Value) {
        v["object_id"] = self.row.id.into();
        v["object_type"] = self.row.kind.into();
        v["object_name"] = self.row.name.clone().into();
    }

    pub fn set_name(&mut self, name: &str) {
        if !name.trim().is_empty() {
            self.row.name = name.to_owned();
            // Pinned snapshots use "name". Decoded packets keep the
            // original wire name and put the observer label in "object_name".
            self.state["name"] = name.into();
        }
    }

    // Only copy state fields. Packet-local flags and hit participants must
    // never replace the identity, coordinates or name of a different entity.
    pub fn update(&mut self, v: &Value, keys: &[&str]) {
        for &key in keys {
            if let Some(value) = v.get(key) {
                self.state[key] = value.clone();
            }
        }
        if let Some(pos) = v.get("position") {
            self.position(&pos["x"], &pos["y"], pos);
        }
    }

    pub fn position(&mut self, x: &Value, y: &Value, data: &Value) {
        if let (Some(x), Some(y)) = (x.as_f64(), y.as_f64()) {
            self.row.position = Some([x as f32, y as f32, 0.0]);
            self.state["position"] = data.clone();
        }
    }
}

// Local bound for the live map, including entities with no position or
// removal notice. A fully occupied 5 × 5 view has 38,400 layer slots.
const MAX_OBJECTS: usize = 49_152;

#[derive(Default)]
pub(in super::super) struct Tracker {
    pub(super) own: Option<i32>,
    pub(super) slots: u8,
    pub(super) level: Option<String>,
    pub(super) expected: Option<String>,
    pub(super) awaiting_level: bool,
    pub(super) hash: Option<i32>,
    pub(super) center: Option<(i32, i32)>,
    pub(super) entries: BTreeMap<u64, Entry>,
    ids: HashMap<Key, u64>,
    pub(super) pending_attackers: HashMap<i32, u64>,
    next: u64,
}

impl Tracker {
    pub(in super::super) fn species_on_level(
        ctx: &CtxMap,
        uid: i32,
        hash: i32,
    ) -> Option<&'static str> {
        if ctx.get::<Self>()?.hash.is_some_and(|id| id != hash) {
            return None;
        }
        Self::species(ctx, uid)
    }

    pub(in super::super) fn species(ctx: &CtxMap, uid: i32) -> Option<&'static str> {
        let id = ctx.get::<Self>()?.entry(Key::Actor(uid))?.state["mob_id"].as_u64()?;
        super::super::catalog::MOB.get(id as usize).copied()
    }

    pub(in super::super) fn slot(ctx: &CtxMap) -> Option<u8> {
        ctx.get::<Self>()?.own.map(|n| n as u8)
    }

    pub(in super::super) fn restart(ctx: &mut CtxMap) {
        // Old pins, filters and earlier packets still refer to local IDs.
        // Advance the ID sequence across streams without inheriting state.
        let next = ctx.get::<Self>().map_or(0, |t| t.next);
        ctx.insert(Self {
            next,
            slots: 250,
            ..Self::default()
        });
    }

    pub(super) fn reserve_attacker(&mut self, uid: i32) -> Option<u64> {
        // HitMob can precede both ProjectileHit and SpawnProjectile. Locally
        // limit unresolved participants until the next game clock update.
        if self.pending_attackers.len() >= 512 {
            return None;
        }
        Some(*self.pending_attackers.entry(uid).or_insert_with(|| {
            self.next += 1;
            self.next
        }))
    }

    pub(super) fn entry(&self, key: Key) -> Option<&Entry> {
        self.entries.get(self.ids.get(&key)?)
    }

    pub(super) fn entry_mut(&mut self, key: Key) -> Option<&mut Entry> {
        self.entries.get_mut(self.ids.get(&key)?)
    }

    pub(super) fn upsert(&mut self, key: Key, v: &mut Value) -> Option<&mut Entry> {
        if self.entries.len() >= MAX_OBJECTS && !self.ids.contains_key(&key) {
            v["tracking_limit"] = true.into();
            return None;
        }
        let id = *self.ids.entry(key).or_insert_with(|| {
            if let Key::Actor(uid) | Key::Projectile(uid) = key
                && let Some(id) = self.pending_attackers.remove(&uid)
            {
                return id;
            }
            self.next += 1;
            self.next
        });
        Some(self.entries.entry(id).or_insert_with(|| {
            let kind = key.kind(self.slots);
            let name = key.label(kind);
            let mut state = json!({"object_id":id,"object_type":kind,"name":name});
            if let Some(level) = &self.level {
                state["level"] = level.clone().into();
            }
            let position = key.cell().map(|(x, y)| {
                let center = |n: i32| (n as f32 + 0.5) * PIXELS as f32;
                state["tile_x"] = x.into();
                state["tile_y"] = y.into();
                [center(x), center(y), 0.0]
            });
            v["transition"] = "appeared".into();
            Entry {
                key,
                row: ObjectRow {
                    id,
                    kind,
                    name,
                    position,
                },
                state,
                expires_at: None,
            }
        }))
    }

    pub(super) fn remove(&mut self, key: Key) -> Option<Entry> {
        self.entries.remove(&self.ids.remove(&key)?)
    }

    pub(super) fn retire(&mut self, key: Key, v: &mut Value, transition: &str) {
        if let Some(entry) = self.remove(key) {
            entry.describe(v);
            v["transition"] = transition.into();
        }
    }

    pub(super) fn replace(&mut self, v: &mut Value, key: Key) {
        let mut row = json!({});
        self.retire(key, &mut row, "left");
        v["left_view"] = json!([row]);
    }

    // PacketObjects snapshots need the IDs which disappeared on this exact
    // packet. Keep them in the decoded history even after dropping live state.
    pub(super) fn leave(&mut self, v: &mut Value, remove: impl Fn(&Entry) -> bool) {
        let keys: Vec<_> = self
            .entries
            .values()
            .filter(|e| remove(e))
            .map(|e| e.key)
            .collect();
        if keys.is_empty() {
            return;
        }
        let mut removed = Vec::new();
        for key in keys {
            let mut row = json!({});
            self.retire(key, &mut row, "left");
            removed.push(row);
        }
        if let Some(rows) = v["left_view"].as_array_mut() {
            rows.extend(removed);
        } else {
            v["left_view"] = removed.into();
        }
    }

    pub(in super::super) fn lookup(ctx: &CtxMap, id: u64) -> Option<(ObjectRow, Value)> {
        let entry = ctx.get::<Self>()?.entries.get(&id)?;
        Some((entry.row.clone(), entry.state.clone()))
    }

    pub(in super::super) fn source() -> ObjectSource {
        ObjectSource {
            list: |ctx| {
                ctx.get::<Self>()
                    .into_iter()
                    .flat_map(|t| t.entries.values())
                    .map(|e| e.row.clone())
                    .collect()
            },
            inspect: |ctx, id| Some(ctx.get::<Self>()?.entries.get(&id)?.state.clone()),
            is_id: |field, id| field == "object_id" && id != 0,
            type_label: |field, label| (field == "object_type").then_some(label),
        }
    }
}

pub(super) fn int(value: &Value) -> Option<i32> {
    value.as_i64().and_then(|n| i32::try_from(n).ok())
}

pub(super) fn link(packet: &mut Packet, prefix: &str, wire: &str) {
    // The local observer ID links back to the actual instance UID (or to
    // the layer slot for an object embedded in a region snapshot).
    if let Some(bits) = packet.field_bits(wire) {
        let key = format!("{prefix}object_id");
        packet
            .metadata
            .offsets_info
            .insert(key.clone(), MetadataValue::from_bits(&bits));
        if bits.start % 8 != 0 || bits.end % 8 != 0 {
            packet.metadata.bit_ranges.insert(key, bits);
        }
    }
}

use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::sync::Arc;

use super::channel::Response;
use super::delta::Field;

#[derive(Clone)]
pub struct Registration {
    pub name: String,
    pub size: u8,
}

#[derive(Clone, Default)]
pub struct Player {
    pub user_id: u32,
    pub name: String,
    pub model: String,
    pub proxy: bool,
    // Delta decoding still needs the old frame after slot reuse. Keep its
    // position off the new player's card until the first entity update.
    pub awaiting_entity: bool,
}

pub type Fields = Map<String, Value>;
pub type Entity = Arc<Fields>;
pub type Entities = BTreeMap<u16, Entity>;

// Labels are supplied by the game after the model precache arrives.
// The engine's model index is local to this map generation.
#[derive(Clone)]
pub struct ModelLabel {
    pub kind: &'static str,
    pub name: String,
    pub brush: Option<super::bsp::Brush>,
    // Shared models can require an additional movetype/solid pair.
    pub physics: Option<(u8, u8)>,
    // The game can distinguish different uses of the same model from
    // its current fields. Resolve this after applying the selected delta.
    pub status: fn(&State, &Fields) -> Option<&'static str>,
}

#[derive(Clone)]
pub struct Snapshot {
    pub sequence: u32,
    pub entities: Entities,
    // AddToFullPack sends an owner slot. Resolve its lifetime at the
    // snapshot that introduced the link, before that slot can be reused.
    pub owner_ids: BTreeMap<u16, u64>,
}

// Descriptions, baselines and frame contents are immutable after publication.
// A new datagram can update the affected records without copying every field
// from the previous snapshots while the UI reads the last completed state.
#[derive(Clone, Default)]
pub struct State {
    // Local lifetimes keep a pinned slot from following its next occupant.
    // The low 16 bits retain the GoldSrc index or a game-defined key.
    pub epoch: u32,
    pub revisions: Arc<BTreeMap<u16, u16>>,
    pub vacant: Arc<BTreeSet<u16>>,
    pub sequence: u32,
    pub time: f32,
    pub generation: i32,
    pub map_crc: u32,
    pub spawn_crc: i32,
    pub max_clients: u8,
    pub local_slot: u16,
    pub playing: bool,
    pub level: String,
    pub registered: Arc<HashMap<u8, Registration>>,
    pub descriptions: Arc<HashMap<String, Vec<Field>>>,
    pub models: Arc<HashMap<u16, String>>,
    pub labels: Arc<HashMap<u16, ModelLabel>>,
    pub sounds: Arc<HashMap<u16, String>>,
    pub events: Arc<HashMap<u16, String>>,
    pub players: Arc<BTreeMap<u16, Player>>,
    pub baselines: Arc<Entities>,
    pub instanced: Arc<Vec<Entity>>,
    pub frames: VecDeque<Arc<Snapshot>>,
    // The local client's origin is normally suppressed in packetentities.
    // Its separate delta stream refers to the same server sequences.
    pub client_frames: VecDeque<(u32, Entity)>,
    pub want_full: bool,
    pub response: Response,
}

impl State {
    pub fn player(&self, id: u16) -> bool {
        (1..=u16::from(self.max_clients)).contains(&id)
    }

    pub fn owner_slot(&self, fields: &Fields) -> Option<u16> {
        let slot = u16::try_from(fields.get("owner")?.as_u64()?).ok()?;
        self.player(slot).then_some(slot)
    }

    pub fn id(&self, key: u16) -> u64 {
        (u64::from(self.epoch) << 32)
            | (u64::from(self.revisions.get(&key).copied().unwrap_or_default()) << 16)
            | u64::from(key)
    }

    pub fn retire(&mut self, key: u16) {
        let revision = Arc::make_mut(&mut self.revisions).entry(key).or_default();
        *revision = revision.wrapping_add(1);
    }

    pub fn identify(&self, id: u16, row: &mut Value) {
        if id == 0 {
            return;
        }
        row["object_id"] = self.id(id).into();
        row["kind"] = self.kind(id).into();
    }

    // The last published frame can still describe a different model.
    // Always use the reconstructed fields of this particular update.
    pub fn describe_entity(&self, id: u16, fields: Option<&Fields>, row: &mut Value) {
        if id == 0 {
            return;
        }
        row["object_id"] = self.id(id).into();
        row["kind"] = self.kind_for(id, fields).into();
        row["name"] = self.label(id, fields).into();
        if !self.player(id)
            && let Some(model) = fields.and_then(|f| self.model(f))
        {
            row["model"] = model.into();
        }
    }

    pub fn name(&self, id: u16) -> String {
        self.label(id, self.fields(id))
    }

    pub fn client_position(&self) -> Option<[f32; 3]> {
        let (_, fields) = self.client_frames.back()?;
        // FL_SPECTATOR and the observer mode in iuser1 describe a camera
        // during sign-on or after death, not a living player's position.
        if fields
            .get("flags")
            .and_then(Value::as_i64)
            .unwrap_or_default()
            & (1 << 26)
            != 0
            || fields
                .get("iuser1")
                .and_then(Value::as_i64)
                .unwrap_or_default()
                != 0
        {
            return None;
        }
        Self::position(fields)
    }

    pub fn fields(&self, id: u16) -> Option<&Fields> {
        if self.vacant.contains(&id) || self.players.get(&id).is_some_and(|p| p.awaiting_entity) {
            return None;
        }
        self.frames.back()?.entities.get(&id).map(AsRef::as_ref)
    }

    pub fn kind(&self, id: u16) -> &'static str {
        self.kind_for(id, self.fields(id))
    }

    pub fn kind_for(&self, id: u16, fields: Option<&Fields>) -> &'static str {
        if self.player(id) {
            "Player"
        } else if let Some(label) = fields.and_then(|f| self.model_label(f)) {
            label.kind
        } else if fields.and_then(|f| self.model(f)).is_some() {
            "Model"
        } else {
            "Entity"
        }
    }

    pub fn model_label(&self, fields: &Fields) -> Option<&ModelLabel> {
        let index = u16::try_from(fields.get("modelindex")?.as_u64()?).ok()?;
        let label = self.labels.get(&index)?;
        if let Some((movement, solid)) = label.physics
            && (fields.get("movetype")? != movement || fields.get("solid")? != solid)
        {
            return None;
        }
        Some(label)
    }

    // Delta values are already in map units. An untransmitted component
    // of the initial zero baseline is zero, not a missing measurement.
    pub fn position(fields: &Fields) -> Option<[f32; 3]> {
        let axes = ["origin[0]", "origin[1]", "origin[2]"];
        axes.iter().any(|key| fields.contains_key(*key)).then(|| {
            axes.map(|key| fields.get(key).and_then(Value::as_f64).unwrap_or_default() as f32)
        })
    }

    pub fn model<'a>(&'a self, fields: &Fields) -> Option<&'a str> {
        self.precached_model(fields, "modelindex")
    }

    pub fn precached_model<'a>(&'a self, fields: &Fields, key: &str) -> Option<&'a str> {
        let index = fields.get(key)?.as_u64()?;
        self.models
            .get(&u16::try_from(index).ok()?)
            .map(String::as_str)
    }

    pub fn label(&self, id: u16, fields: Option<&Fields>) -> String {
        if let Some(player) = self.players.get(&id)
            && !player.name.is_empty()
        {
            return player.name.clone();
        }
        if !self.player(id)
            && let Some(fields) = fields
        {
            if let Some(label) = self.model_label(fields) {
                if let Some(status) = (label.status)(self, fields) {
                    return format!("{} · {status} · #{id}", label.name);
                }
                return format!("{} · #{id}", label.name);
            }
            if let Some(model) = self.model(fields) {
                return format!("{model} · #{id}");
            }
        }
        let mut label = if self.player(id) {
            match self
                .players
                .get(&id)
                .map(|p| p.model.as_str())
                .filter(|m| !m.is_empty())
            {
                Some(model) => format!("Player slot {id} · {model}"),
                None => format!("Player slot {id}"),
            }
        } else if id == 0 {
            format!("Map {}", self.level)
        } else {
            match fields.and_then(|f| f.get("modelindex")) {
                Some(index) => format!("Map model {index} · #{id}"),
                None => format!("No model · #{id}"),
            }
        };
        if let Some(fields) = fields {
            if self.player(id) {
                if let Some(model) = self.model(fields) {
                    label = format!("{model} · {label}");
                } else if let Some(index) = fields.get("modelindex") {
                    label.push_str(&format!(" · model {index}"));
                }
            }
            if let Some([x, y, z]) = Self::position(fields) {
                label.push_str(&format!(" ({x:.0}, {y:.0}, {z:.0})"));
            }
        }
        label
    }

    pub fn reset(&mut self) {
        *self = Self {
            epoch: self.epoch.wrapping_add(1),
            playing: self.playing,
            sequence: self.sequence,
            response: std::mem::take(&mut self.response),
            ..Self::default()
        };
    }
}

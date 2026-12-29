use serde_json::{Map, Value, json};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use super::{Catalog, View, catalog::body_name, labels};
use crate::client::{ObjectRow, Packet};
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::opcodes::Opcode;
use crate::plugins::games::uo::protocol;

// ServUO assigns serials 1..=0x3FFFFFFF to mobiles and 0x40000000..=0x7FFFFFFF to items.
pub(in crate::plugins::games::uo) const FIRST_ITEM: u32 = 0x4000_0000;

// Local cache and queue bounds. Shards can omit removals for container contents
// and advertise properties faster than the client drains either lookup queue.
const MAX_KNOWN_OBJECTS: usize = 16_384;
const MAX_PENDING_PER_QUEUE: usize = 512;

// For outgoing 0xD6, this plugin groups up to 16 serials (64 payload bytes).
// ClassicUO groups 15. ServUO derives the count from the packet length.
const PROPERTY_BATCH_SIZE: usize = 16;

#[derive(Clone, Copy)]
enum Model {
    Mobile(u16),
    Item(u16),
    Multi(u16),
    Damageable(u16),
}

impl Model {
    fn label(self, catalog: &Catalog) -> Option<&str> {
        match self {
            Self::Mobile(body) => body_name(body),
            Self::Item(graphic) | Self::Damageable(graphic) => catalog.item(graphic),
            Self::Multi(_) => None,
        }
    }

    fn kind(self, catalog: &Catalog) -> &'static str {
        match self {
            Self::Mobile(body) => catalog.kind(body).unwrap_or("Mobile"),
            Self::Item(_) => "Item",
            Self::Multi(_) => "Multi",
            Self::Damageable(_) => "Damageable",
        }
    }

    fn fields(self) -> (&'static str, &'static str, u16) {
        match self {
            Self::Mobile(body) => ("body", "body_name", body),
            Self::Item(id) | Self::Multi(id) | Self::Damageable(id) => {
                ("graphic", "graphic_name", id)
            }
        }
    }

    fn describe(self, row: &mut View, removing: bool) {
        row.info("serial", "object_type", self.kind(row.catalog));
        let (field, label, id) = self.fields();
        if let Some(value) = self.label(row.catalog) {
            row.info("serial", label, value);
        } else if removing {
            row.info("serial", field, id);
        }
    }
}

#[derive(Clone, Default)]
struct Identity {
    name: Option<Arc<str>>,
    model: Option<Model>,
    position: Option<(u16, u16, i16)>,
    visible: bool,
    fields: Arc<Map<String, Value>>,
    removed: bool,
    seen: u64,
    queried: bool,
    revision: Option<u32>,
}

impl Identity {
    fn visible_model(&self) -> Option<Model> {
        self.model.filter(|_| self.visible && !self.removed)
    }

    fn update(&mut self, row: &View, opcode: u8) {
        // 0x11 nests mana and stamina in stats. 0x2D and the single-attribute
        // updates change the same values directly.
        if opcode == Opcode::MOBILE_STATUS
            && let Some(stats) = row.fields.get("stats").and_then(Value::as_object)
        {
            for (key, value) in stats {
                self.set(key, value);
            }
        }
        // A speech hue or damage amount belongs to the event, not the object.
        let fields: &[&str] = match opcode {
            Opcode::UPDATE_HITS => return self.attribute(row, "hits", "max_hits"),
            Opcode::UPDATE_STAMINA => return self.attribute(row, "stamina", "max_stamina"),
            Opcode::UPDATE_MANA => return self.attribute(row, "mana", "max_mana"),
            Opcode::MOBILE_STATUS | Opcode::MOBILE_ATTRIBUTES => &[
                "hits",
                "max_hits",
                "mana",
                "max_mana",
                "stamina",
                "max_stamina",
                "combat",
                "modifiers",
                "race_name",
                "stat_cap",
                "max_weight",
                "followers",
                "max_followers",
            ],
            Opcode::OBJECT_PROPERTIES => {
                if let Some(properties) = row.fields.get("properties").and_then(Value::as_array) {
                    let lines: Vec<_> = properties
                        .iter()
                        .filter_map(|p| p.get("text").cloned())
                        .collect();
                    self.set("properties", &Value::Array(lines));
                }
                return;
            }
            _ if row.fields.contains_key("body") => &[
                "direction",
                "running",
                "flags",
                "notoriety_name",
                "hue",
                "hue_name",
            ],
            _ if row.fields.contains_key("graphic") && !row.fields.contains_key("message_type") => {
                for key in ["owner", "container", "layer_name", "grid_index"] {
                    if self.fields.contains_key(key) && !row.fields.contains_key(key) {
                        Arc::make_mut(&mut self.fields).shift_remove(key);
                    }
                }
                &[
                    "flags",
                    "hue",
                    "hue_name",
                    "amount",
                    "layer_name",
                    "container",
                    "owner",
                    "grid_index",
                ]
            }
            _ => return,
        };
        for &key in fields {
            if let Some(value) = row.fields.get(key).filter(|v| !v.is_null()) {
                self.set(key, value);
            }
        }
    }

    fn attribute(&mut self, row: &View, current: &str, max: &str) {
        if let (Some(value), Some(limit)) = (row.fields.get("current"), row.fields.get("maximum")) {
            self.set(current, value);
            self.set(max, limit);
        }
    }

    fn set(&mut self, key: &str, value: &Value) {
        if self.fields.get(key) != Some(value) {
            Arc::make_mut(&mut self.fields).insert(key.to_owned(), value.clone());
        }
    }
}

#[derive(Default)]
pub struct Objects {
    active_abilities: BTreeSet<u16>,
    known: HashMap<u32, Identity>,
    tick: u64,
    names: BTreeSet<u32>,
    properties: BTreeSet<u32>,
    selected_name: Option<Arc<str>>,
    location: Location,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Location {
    player: Option<u32>,
    position: Option<(u16, u16)>,
    map: Option<u32>,
}

impl Location {
    fn map_name(&self) -> Option<&'static str> {
        self.map.and_then(|m| labels::MAPS.get(m as usize)).copied()
    }
}

// A query may be sent between decoding and SetContext. Only edit the affected
// serials so a pending update cannot put a sent request back in the queue.
enum QueryChange {
    RequestName(u32),
    RequestProperties(u32),
    CancelName(u32),
    CancelProperties(u32),
}

#[derive(Default)]
pub struct ObjectChanges {
    ability: Option<(u16, bool)>,
    entries: HashMap<u32, Identity>,
    location: Location,
    queries: Vec<QueryChange>,
}

// Nested records in one packet can refer to an earlier record. Read those
// changes first, and only copy an identity when the packet touches it.
struct Observation<'a> {
    objects: &'a Objects,
    changes: ObjectChanges,
}

fn serial(row: &View, key: &str) -> Option<u32> {
    row.number(key).filter(|id| (1..0x8000_0000).contains(id))
}

fn world_position(row: &View) -> Option<(u16, u16, i16)> {
    let z = i16::try_from(row.fields.get("z")?.as_i64()?).ok()?;
    Some((row.id("x")?, row.id("y")?, z))
}

fn name(text: &str) -> Option<&str> {
    let text = text.trim();
    (!text.is_empty()
        && text.len() <= 256
        && !text.eq_ignore_ascii_case("system")
        && !text.starts_with('#')
        && !text.chars().any(char::is_control))
    .then_some(text)
}

impl Objects {
    // Freeze labels at the request's position in the stream. Never schedule
    // lookups or treat a request as a change in the world.
    pub fn describe_request(&self, row: &mut View) {
        let lookup = Observation {
            objects: self,
            changes: ObjectChanges::default(),
        };
        for field in [
            "serial",
            "target",
            "item",
            "vendor",
            "spellbook",
            "mobile",
            "container",
        ] {
            lookup.reference(row, field);
        }
        row.each("items", |item| lookup.reference(item, "serial"));
        if let Some(id) = serial(row, "serial")
            && self.location.player == Some(id)
        {
            row.info("serial", "is_self", true);
        }
        // A double-click carries only a serial. Preserve the known artwork
        // before a stack update or removal can change its identity.
        if let Some(id) = serial(row, "serial")
            && let Some(Model::Item(graphic)) =
                self.known.get(&id).and_then(Identity::visible_model)
        {
            row.info("serial", "item_graphic", graphic);
        }
    }

    pub fn row(&self, id: u32, catalog: &Catalog) -> Option<ObjectRow> {
        let entry = self.known.get(&id)?;
        let model = entry.visible_model()?;
        Some(ObjectRow {
            id: id.into(),
            kind: model.kind(catalog),
            name: entry
                .name
                .as_deref()
                .or_else(|| model.label(catalog))
                .unwrap_or_default()
                .into(),
            position: entry
                .position
                .map(|(x, y, z)| [x.into(), y.into(), z.into()]),
        })
    }

    pub fn list(&self, catalog: &Catalog) -> Vec<ObjectRow> {
        self.known
            .keys()
            .filter_map(|&id| self.row(id, catalog))
            .collect()
    }

    pub fn inspect(&self, id: u32, catalog: &Catalog) -> Option<Value> {
        let entry = self.known.get(&id)?;
        let model = entry.visible_model()?;
        let mut state = json!({"serial": id, "object_type": model.kind(catalog)});
        if let Some(name) = &entry.name {
            state["name"] = name.as_ref().into();
        }
        if self.location.player == Some(id) {
            state["is_self"] = true.into();
        }
        let (field, label, index) = model.fields();
        state[field] = index.into();
        if let Some(name) = model.label(catalog) {
            state[label] = name.into();
        }
        if let Some((x, y, z)) = entry.position {
            state["x"] = x.into();
            state["y"] = y.into();
            state["z"] = z.into();
            if let Some(map) = self.location.map_name() {
                state["map"] = map.into();
            }
        }
        state.as_object_mut()?.extend(entry.fields.as_ref().clone());
        Some(state)
    }

    #[cfg(any(feature = "recording", feature = "replay"))]
    pub fn selected_character(&self) -> Option<&str> {
        self.selected_name.as_deref()
    }

    pub fn select_character(&mut self, name: String) {
        self.selected_name = Some(name.into());
    }

    pub fn observe(&self, row: &mut View, opcode: u8, version: [u8; 4]) -> Option<ObjectChanges> {
        let mut observation = Observation {
            objects: self,
            changes: ObjectChanges {
                location: self.location,
                ..ObjectChanges::default()
            },
        };
        observation.annotate(row, opcode, version);
        observation.schedule(row, opcode);
        let changes = observation.changes;

        if changes.location == self.location
            && changes.ability.is_none()
            && changes.entries.is_empty()
            && changes.queries.is_empty()
        {
            return None;
        }

        Some(changes)
    }

    pub fn apply(&mut self, changes: ObjectChanges) {
        if self.location.map.is_some() && self.location.map != changes.location.map {
            self.known.clear();
            self.names.clear();
            self.properties.clear();
            self.tick = 0;
        }

        self.location = changes.location;
        if let Some((id, active)) = changes.ability {
            if active {
                self.active_abilities.insert(id);
            } else {
                self.active_abilities.remove(&id);
            }
        }

        for (id, mut entry) in changes.entries {
            if self.known.len() >= MAX_KNOWN_OBJECTS {
                // Keep the most recent half to avoid pruning on every insertion.
                let oldest = self.tick.saturating_sub((MAX_KNOWN_OBJECTS / 2) as u64);
                self.known.retain(|_, entry| entry.seen > oldest);
            }

            self.tick += 1;
            entry.seen = self.tick;
            self.known.insert(id, entry);
        }

        for change in changes.queries {
            match change {
                QueryChange::RequestName(id) => self.names.insert(id),
                QueryChange::RequestProperties(id) => self.properties.insert(id),
                QueryChange::CancelName(id) => self.names.remove(&id),
                QueryChange::CancelProperties(id) => self.properties.remove(&id),
            };
        }
    }

    pub fn next_query(&mut self, config: &Config) -> anyhow::Result<Option<Packet>> {
        let mut objects = Vec::new();

        while objects.len() < PROPERTY_BATCH_SIZE
            && let Some(id) = self.properties.pop_first()
        {
            if !self.known.contains_key(&id) {
                continue;
            }

            // Legacy 0xBF subcommand 0x10 requests properties for a single serial.
            if config.game.version < [5, 0, 9, 0] {
                return protocol::request(
                    Opcode::EXTENDED_COMMAND,
                    json!({ "command": 0x10, "serial": id }),
                    config,
                )
                .map(Some);
            }

            objects.push(json!({ "serial": id }));
        }

        if !objects.is_empty() {
            return protocol::request(
                Opcode::OBJECT_PROPERTIES,
                json!({ "objects": objects }),
                config,
            )
            .map(Some);
        }

        while let Some(id) = self.names.pop_first() {
            if self.known.get(&id).is_some_and(|o| o.name.is_none()) {
                return protocol::request(Opcode::MOBILE_NAME, json!({ "serial": id }), config)
                    .map(Some);
            }
        }

        Ok(None)
    }
}

impl Observation<'_> {
    fn get(&self, id: u32) -> Option<&Identity> {
        self.changes
            .entries
            .get(&id)
            .or_else(|| self.objects.known.get(&id))
    }

    fn record(&mut self, id: u32) -> &mut Identity {
        self.changes
            .entries
            .entry(id)
            .or_insert_with(|| self.objects.known.get(&id).cloned().unwrap_or_default())
    }

    // Keep a removed identity for duplicate removals and late replies.
    // A fresh appearance may reuse the same serial.
    fn active(&mut self, id: u32) -> &mut Identity {
        let entry = self.record(id);
        if entry.removed {
            *entry = Identity::default();
        }
        entry
    }

    // Keep requests separate from passive decoding. Prefer a shard's advertised
    // tooltip over a name request when both arrive in the same update.
    fn schedule(&mut self, row: &View, opcode: u8) {
        if opcode == Opcode::PROPERTY_LIST_INFO {
            if let (Some(id), Some(hash)) = (serial(row, "serial"), row.number("hash"))
                && self.objects.properties.len() < MAX_PENDING_PER_QUEUE
            {
                let entry = self.active(id);
                // ServUO sets bit 30 in 0xDC but omits it from the 0xD6 reply.
                if entry.revision != Some(hash) && entry.revision != Some(hash & !0x4000_0000) {
                    entry.revision = Some(hash);
                    self.changes
                        .queries
                        .push(QueryChange::RequestProperties(id));
                }
            }
        } else if matches!(
            opcode,
            Opcode::MOBILE_INCOMING
                | Opcode::MOBILE_INCOMING_NEW
                | Opcode::MOBILE_MOVING
                | Opcode::MOBILE_MOVING_NEW
        ) && self.objects.names.len() < MAX_PENDING_PER_QUEUE
        {
            let mobile = row
                .fields
                .get("mobile")
                .and_then(Value::as_object)
                .unwrap_or(row.fields);
            if let Some(id) = mobile
                .get("serial")
                .and_then(Value::as_u64)
                .and_then(|v| u32::try_from(v).ok())
                && id < FIRST_ITEM
                && self
                    .get(id)
                    .is_some_and(|entry| entry.name.is_none() && !entry.queried)
            {
                self.record(id).queried = true;
                self.changes.queries.push(QueryChange::RequestName(id));
            }
        }
    }

    fn remember_name(&mut self, row: &View, text: Option<&str>) {
        if let Some(id) = serial(row, "serial")
            && let Some(value) = text.and_then(name)
        {
            self.record(id).name = Some(value.into());
            self.changes.queries.push(QueryChange::CancelName(id));
        }
    }

    fn remember_model(&mut self, row: &View, model: Model) {
        if let Some(id) = serial(row, "serial") {
            let entry = self.active(id);
            entry.model = Some(model);
            entry.visible = true;
            // A container or equipment update has no world Z coordinate.
            entry.position = world_position(row);
        }
    }

    fn boat_position(&mut self, row: &mut View) {
        if let Some(id) = serial(row, "serial") {
            self.active(id).position = world_position(row);
            self.location(row);
        }
    }

    fn describe(&mut self, row: &mut View, opcode: u8) {
        let Some(id) = serial(row, "serial") else {
            return;
        };
        let removing = opcode == Opcode::REMOVE_OBJECT;
        if self.get(id).is_some_and(|entry| removing || !entry.removed) {
            let map = self.changes.location.map_name();
            let entry = self.record(id);
            if removing && matches!(entry.visible_model(), Some(Model::Mobile(_))) {
                row.info("serial", "left_view", true);
            }
            entry.removed = removing;
            if entry.visible && !removing {
                entry.update(row, opcode);
            }
            if removing && let Some((x, y, z)) = entry.position {
                let mut position = json!({ "x": x, "y": y, "z": z });
                if let Some(map) = map {
                    position["map_name"] = map.into();
                }
                row.info("serial", "last_position", position);
            }
            if let Some(model) = entry.model {
                model.describe(row, removing);
            }
            if let Some(value) = &entry.name {
                row.info("serial", "name", value.as_ref());
            }
        }
        if matches!(
            opcode,
            Opcode::MOBILE_INCOMING | Opcode::MOBILE_INCOMING_NEW
        ) && !row.fields.contains_key("name")
        {
            row.info("serial", "name_status", "Name not received yet");
        }
        if removing {
            let kind = if id < FIRST_ITEM { "Mobile" } else { "Item" };
            row.info("serial", "object_type", kind);
            let identified = self
                .get(id)
                .is_some_and(|entry| entry.name.is_some() || entry.model.is_some());
            let description = match (id < FIRST_ITEM, identified) {
                (true, false) => {
                    "Remove a character or creature from view. Name and model unknown."
                }
                (false, false) => "Remove an item from view. Name and graphic unknown.",
                (true, true) => "Remove a character or creature from view.",
                (false, true) => "Remove an item from view.",
            };
            row.info("object_type", "description", description);
            self.changes.queries.push(QueryChange::CancelName(id));
            self.changes.queries.push(QueryChange::CancelProperties(id));
        }
        row.add("serial", "serial_hex", format!("0x{id:08X}"));
        if self.changes.location.player == Some(id) {
            row.info("serial", "is_self", true);
        }
    }

    fn reference(&self, row: &mut View, key: &str) {
        let Some(id) = serial(row, key) else {
            return;
        };

        let Some(entry) = self.get(id).filter(|e| !e.removed) else {
            return;
        };
        if let Some(model) = entry.model
            && matches!(
                key,
                "attacker" | "defender" | "vendor" | "serial" | "item" | "target" | "spellbook"
            )
        {
            row.info(key, &format!("{key}_type"), model.kind(row.catalog));
        }
        let label = entry
            .name
            .as_deref()
            .or_else(|| entry.model?.label(row.catalog));
        if let Some(label) = label {
            row.info(key, &format!("{key}_name"), label);
        }
    }

    // Only world positions use this grid. Coordinates inside a bag are pixels.
    fn location(&mut self, row: &mut View) {
        let (Some(x), Some(y)) = (row.id("x"), row.id("y")) else {
            return;
        };
        let location = &mut self.changes.location;
        if let Some(map) = location.map_name() {
            row.info("z", "map_name", map);
        }
        if location.player.is_some() && location.player == serial(row, "serial") {
            location.position = Some((x, y));
        } else if let Some((px, py)) = location.position {
            row.info("y", "distance_tiles", x.abs_diff(px).max(y.abs_diff(py)));
        }
    }

    fn mobile(&mut self, row: &mut View, version: [u8; 4], opcode: u8) {
        self.location(row);
        labels::mobile(row, version);
        if let Some(body) = row.id("body") {
            // A shard may resend the same full mobile and equipment several
            // times at login. Preserve only actual visibility transitions.
            if let Some(id) = serial(row, "serial") {
                let previous = self
                    .get(id)
                    .filter(|entry| matches!(entry.visible_model(), Some(Model::Mobile(_))));
                if previous.is_none() && Some(id) != self.changes.location.player {
                    row.info("serial", "entered_view", true);
                } else if let Some(entry) = previous
                    && (Some(id) != self.changes.location.player
                        || matches!(
                            opcode,
                            Opcode::MOBILE_MOVING
                                | Opcode::MOBILE_MOVING_NEW
                                | Opcode::MOBILE_UPDATE
                        ))
                {
                    // A movement packet can also be a turn in place or a
                    // refresh of flags. Compare before overwriting the model.
                    if let (Some((x, y, z)), Some(position)) = (entry.position, world_position(row))
                        && position != (x, y, z)
                    {
                        row.info("x", "previous_position", json!({"x": x, "y": y, "z": z}));
                    } else if let Some(old) = entry.fields.get("direction").and_then(Value::as_str)
                        && row.text("direction").is_some_and(|new| new != old)
                    {
                        row.info("direction", "previous_direction", old);
                    }
                }
            }
            self.remember_model(row, Model::Mobile(body));
            if let Some(id) = self.changes.location.player
                && serial(row, "serial") == Some(id)
                && let Some(name) = &self.objects.selected_name
            {
                self.record(id).name.get_or_insert_with(|| name.clone());
            }
        }
    }

    fn item(&mut self, row: &mut View, version: [u8; 4]) {
        row.label("layer", labels::LAYERS);
        row.label("object_type", &["Item", "Mobile", "Multi", "Damageable"]);
        self.reference(row, "owner");
        self.reference(row, "container");
        if let Some(index) = row.number("grid_index").and_then(|v| u8::try_from(v).ok()) {
            row.add(
                "grid_index",
                "grid_index_description",
                labels::grid_index(index),
            );
        }
        let Some(mut graphic) = row.id("graphic") else {
            return;
        };
        if row.number("object_type") == Some(1) {
            labels::mobile_flags(row, version);
        } else {
            row.mask("flags", &[(0x20, "MOVABLE"), (0x80, "HIDDEN")]);
            row.label("light", labels::LIGHTS);
        }
        match row.number("object_type") {
            Some(1) => {
                self.remember_model(row, Model::Mobile(graphic));
                if let Some(label) = body_name(graphic) {
                    row.add("graphic", "body_name", label);
                }
                return;
            }
            Some(2) => {
                self.remember_model(row, Model::Multi(graphic));
                return;
            }
            _ => {}
        }
        // The legacy world-item decoder already includes the offset in graphic.
        if !row.fields.contains_key("graphic_flags")
            && let Some(offset) = row.fields.get("graphic_offset").and_then(Value::as_i64)
        {
            let Ok(adjusted) = u16::try_from(i64::from(graphic) + offset) else {
                return;
            };
            graphic = adjusted;
        }
        let model = if row.number("object_type") == Some(3) {
            Model::Damageable(graphic)
        } else {
            Model::Item(graphic)
        };
        self.remember_model(row, model);
        if let Some(label) = row.catalog.item(graphic) {
            row.add("graphic", "graphic_name", label);
        }
    }

    fn properties(&mut self, row: &mut View) {
        if let Some(id) = serial(row, "serial") {
            self.record(id).revision = row.number("properties_hash");
            self.changes.queries.push(QueryChange::CancelProperties(id));
        }
        row.each("properties", super::properties::annotate);
        let Some(first) = row.fields.get("properties").and_then(|v| v.get(0)) else {
            return;
        };
        // The mobile header carries prefix, name and title. Keep the title out
        // of the identity used on movement and combat packets.
        let label = if first["localized_text_id"] == 1050045 {
            first["arguments"].get(1).and_then(Value::as_str)
        } else {
            first["text"].as_str()
        };
        self.remember_name(row, label);
    }

    fn annotate(&mut self, row: &mut View, opcode: u8, version: [u8; 4]) {
        match opcode {
            Opcode::MOBILE_INCOMING | Opcode::MOBILE_INCOMING_NEW => {
                // Older versions have a flat layout, modern 0x78 nests the mobile.
                if row.fields.contains_key("mobile") {
                    row.each("mobile", |mobile| {
                        self.mobile(mobile, version, opcode);
                        labels::packet(mobile, opcode);
                        self.describe(mobile, opcode);
                    });
                } else {
                    self.mobile(row, version, opcode);
                }
                row.each("equipment", |item| {
                    self.item(item, version);
                    self.describe(item, opcode);
                });
            }
            Opcode::LOGIN_CONFIRM => {
                self.changes.location.player = serial(row, "serial");
                self.mobile(row, version, opcode);
            }
            Opcode::MOVE_REJECT | Opcode::SERVER_CHANGE => {
                if opcode == Opcode::SERVER_CHANGE {
                    if let Some(id) = self.changes.location.player {
                        row.info("x", "player", id);
                    }
                    if let Some(name) = self.changes.location.map_name() {
                        row.info("y", "map_name", name);
                    }
                    if let Some((x, y)) = self.changes.location.position {
                        row.info("x", "previous_position", json!({"x": x, "y": y}));
                    }
                }
                self.changes.location.position = row.id("x").zip(row.id("y"));
                if let Some(id) = self.changes.location.player
                    && self.get(id).is_some()
                {
                    self.record(id).position = world_position(row);
                }
            }
            // The acknowledgement alone does not include the new coordinates.
            Opcode::MOVE_ACK => self.changes.location.position = None,
            Opcode::MOBILE_UPDATE | Opcode::MOBILE_MOVING | Opcode::MOBILE_MOVING_NEW => {
                self.mobile(row, version, opcode)
            }
            Opcode::MOBILE_NAME | Opcode::MOBILE_STATUS => {
                self.remember_name(row, row.text("name"))
            }
            Opcode::ASCII_MESSAGE
            | Opcode::UNICODE_MESSAGE
            | Opcode::LOCALIZED_MESSAGE
            | Opcode::LOCALIZED_AFFIX => {
                row.translate("localized_text_id", "text", "arguments");
                if row.number("message_type") == Some(10)
                    && let Some((id, name)) = row.text("text").and_then(super::spells::incantation)
                {
                    // The ID is inferred from the words, not sent by the server.
                    row.info("text", "spell", id);
                    row.info("spell", "spell_name", name);
                }
                self.remember_name(row, row.text("name"));
                // Speech can identify a speaker before its first movement.
                if let Some(id) = serial(row, "serial")
                    && let Some(graphic) = row.id("graphic").filter(|g| !matches!(g, 0 | 0xFFFF))
                {
                    self.record(id).model.get_or_insert(if id < FIRST_ITEM {
                        Model::Mobile(graphic)
                    } else {
                        Model::Item(graphic)
                    });
                }
            }
            Opcode::OBJECT_PROPERTIES => self.properties(row),
            Opcode::WORLD_ITEM | Opcode::WORLD_ITEM_SA => {
                self.location(row);
                self.item(row, version);
            }
            Opcode::EQUIP_ITEM => self.item(row, version),
            Opcode::CONTAINER_ITEM
            | Opcode::CONTAINER_CONTENTS
            | Opcode::PACKET_LIST
            | Opcode::SELL_LIST => {
                if opcode == Opcode::SELL_LIST {
                    self.reference(row, "vendor");
                }
                let key = if opcode == Opcode::CONTAINER_ITEM {
                    "item"
                } else {
                    "items"
                };
                row.each(key, |item| {
                    if opcode == Opcode::PACKET_LIST {
                        self.location(item);
                    }
                    self.item(item, version);
                    self.describe(item, opcode);
                });
            }
            Opcode::BOAT_MOVEMENT => {
                self.boat_position(row);
                row.each("entities", |entity| {
                    self.boat_position(entity);
                    self.describe(entity, opcode);
                });
            }
            Opcode::CORPSE_EQUIPMENT => row.each("equipment", |item| {
                item.label("layer", labels::LAYERS);
                self.describe(item, opcode);
            }),
            Opcode::SWING => {
                self.reference(row, "attacker");
                self.reference(row, "defender");
            }
            Opcode::BUY_LIST | Opcode::VENDOR_BUY => self.reference(row, "vendor"),
            Opcode::MOBILE_STATUS_CHANGE => self.reference(row, "attacker"),
            Opcode::FOLLOW => {
                self.reference(row, "target");
                self.reference(row, "follower");
            }
            Opcode::EFFECT
            | Opcode::HUED_EFFECT
            | Opcode::PARTICLE_EFFECT
            | Opcode::DRAG_ANIMATION => {
                self.reference(row, "source");
                self.reference(row, "target");
            }
            // ServUO sends a bank of inactive 0xBF/0x25 abilities on login.
            Opcode::EXTENDED_COMMAND if row.number("command") == Some(0x25) => {
                if let Some(id) = row.id("spell")
                    && let Some(active) = row.fields.get("active").and_then(Value::as_bool)
                    && self.objects.active_abilities.contains(&id) != active
                {
                    row.info("active", "ability_changed", true);
                    self.changes.ability = Some((id, active));
                }
            }
            Opcode::EXTENDED_COMMAND if row.number("command") == Some(8) => {
                let map = row.number("map");
                if self.changes.location.map != map {
                    row.info("map", "map_changed", true);
                    if self.changes.location.map.is_some() {
                        self.changes.location.position = None;
                    }
                }
                self.changes.location.map = map;
            }
            _ => {}
        }
        self.describe(row, opcode);
        if opcode == Opcode::MOBILE_ANIMATION {
            labels::animation(row);
        }
    }
}

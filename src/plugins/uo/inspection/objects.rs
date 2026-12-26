use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, OnceLock};

use super::{Catalog, View, catalog::body_name, labels};
use crate::client::Packet;
use crate::plugins::uo::config::Config;
use crate::plugins::uo::opcodes::Opcode;
use crate::plugins::uo::protocol;

const FIRST_ITEM: u32 = 0x4000_0000;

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

    fn describe(self, row: &mut View, removing: bool) {
        let (kind, id) = match self {
            Self::Mobile(body) => (row.catalog.kind(body).unwrap_or("Mobile"), body),
            Self::Item(graphic) => ("Item", graphic),
            Self::Multi(graphic) => ("Multi", graphic),
            Self::Damageable(graphic) => ("Damageable", graphic),
        };
        row.info("serial", "object_type", kind);
        let (field, label) = match self {
            Self::Mobile(_) => ("body", "body_name"),
            _ => ("graphic", "graphic_name"),
        };
        if let Some(value) = self.label(row.catalog) {
            row.info("serial", label, value);
        } else if removing {
            row.info("serial", field, id);
        }
    }
}

#[derive(Default)]
struct Identity {
    name: Option<String>,
    model: Option<Model>,
    position: Option<(u16, u16, i16)>,
    removed: bool,
    seen: u64,
    queried: bool,
    revision: Option<u32>,
}

#[derive(Default)]
pub(super) struct Objects {
    known: HashMap<u32, Identity>,
    tick: u64,
    names: BTreeSet<u32>,
    properties: BTreeSet<u32>,
    player: Option<u32>,
    pub(super) selected_name: Arc<OnceLock<String>>,
    position: Option<(u16, u16)>,
    map: Option<u32>,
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
    // Keep requests separate from passive decoding. Prefer a shard's advertised
    // tooltip over a name request when both arrive in the same update.
    pub fn schedule(&mut self, row: &View, opcode: u8) {
        const LIMIT: usize = 512;
        if opcode == Opcode::PROPERTY_LIST_INFO {
            if let (Some(id), Some(hash)) = (serial(row, "serial"), row.number("hash"))
                && self.properties.len() < LIMIT
            {
                let entry = self.active(id);
                // ServUO sets bit 30 in 0xDC but omits it from the 0xD6 reply.
                if entry.revision != Some(hash) && entry.revision != Some(hash & !0x4000_0000) {
                    entry.revision = Some(hash);
                    self.properties.insert(id);
                }
            }
        } else if matches!(
            opcode,
            Opcode::MOBILE_INCOMING
                | Opcode::MOBILE_INCOMING_NEW
                | Opcode::MOBILE_MOVING
                | Opcode::MOBILE_MOVING_NEW
        ) && self.names.len() < LIMIT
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
                && let Some(entry) = self.known.get_mut(&id)
                && entry.name.is_none()
                && !entry.queried
            {
                entry.queried = true;
                self.names.insert(id);
            }
        }
    }

    pub fn next_query(&mut self, config: &Config) -> anyhow::Result<Option<Packet>> {
        let mut objects = Vec::new();
        while objects.len() < 16
            && let Some(id) = self.properties.pop_first()
        {
            if !self.known.contains_key(&id) {
                continue;
            }
            if config.game.version < [5, 0, 9, 0] {
                return protocol::request(
                    Opcode::EXTENDED_COMMAND,
                    json!({"command":16,"serial":id}),
                    config,
                )
                .map(Some);
            }
            objects.push(json!({"serial":id}));
        }
        if !objects.is_empty() {
            return protocol::request(
                Opcode::OBJECT_PROPERTIES,
                json!({"objects":objects}),
                config,
            )
            .map(Some);
        }
        while let Some(id) = self.names.pop_first() {
            if self.known.get(&id).is_some_and(|o| o.name.is_none()) {
                return protocol::request(Opcode::MOBILE_NAME, json!({"serial":id}), config)
                    .map(Some);
            }
        }
        Ok(None)
    }

    fn record(&mut self, id: u32) -> &mut Identity {
        // Shards don't always send removal for contents of closed containers.
        const LIMIT: usize = 16384;
        if self.known.len() >= LIMIT {
            let oldest = self.tick.saturating_sub((LIMIT / 2) as u64);
            self.known.retain(|_, entry| entry.seen > oldest);
        }
        self.tick += 1;
        let entry = self.known.entry(id).or_default();
        entry.seen = self.tick;
        entry
    }

    // Keep a removed identity in the bounded registry for duplicate removals
    // and late replies. A fresh appearance may reuse the same serial.
    fn active(&mut self, id: u32) -> &mut Identity {
        let entry = self.record(id);
        if entry.removed {
            *entry = Identity {
                seen: entry.seen,
                ..Identity::default()
            };
        }
        entry
    }

    fn remember_name(&mut self, row: &View, text: Option<&str>) {
        if let Some(id) = serial(row, "serial")
            && let Some(value) = text.and_then(name)
        {
            self.record(id).name = Some(value.to_owned());
            self.names.remove(&id);
        }
    }

    fn remember_model(&mut self, row: &View, model: Model) {
        if let Some(id) = serial(row, "serial") {
            let entry = self.active(id);
            entry.model = Some(model);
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
        if let Some(entry) = self.known.get_mut(&id).filter(|e| removing || !e.removed) {
            self.tick += 1;
            entry.seen = self.tick;
            entry.removed = removing;
            if removing && let Some((x, y, z)) = entry.position {
                let mut position = json!({ "x": x, "y": y, "z": z });
                if let Some(map) = self.map.and_then(|m| labels::MAPS.get(m as usize)) {
                    position["map_name"] = (*map).into();
                }
                row.info("serial", "last_position", position);
            }
            if let Some(model) = entry.model {
                model.describe(row, removing);
            }
            if let Some(value) = &entry.name {
                row.info("serial", "name", value.as_str());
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
                .known
                .get(&id)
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
            self.names.remove(&id);
            self.properties.remove(&id);
        }
        row.add("serial", "serial_hex", format!("0x{id:08X}"));
        if self.player == Some(id) {
            row.info("serial", "is_self", true);
        }
    }

    fn reference(&self, row: &mut View, key: &str) {
        let Some(id) = serial(row, key) else { return };
        let Some(entry) = self.known.get(&id).filter(|e| !e.removed) else {
            return;
        };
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
        if let Some(map) = self.map.and_then(|m| labels::MAPS.get(m as usize)) {
            row.info("z", "map_name", *map);
        }
        if self.player.is_some() && self.player == serial(row, "serial") {
            self.position = Some((x, y));
        } else if let Some((px, py)) = self.position {
            row.info("y", "distance_tiles", x.abs_diff(px).max(y.abs_diff(py)));
        }
    }

    fn mobile(&mut self, row: &mut View, version: [u8; 4]) {
        self.location(row);
        labels::mobile(row, version);
        if let Some(body) = row.id("body") {
            self.remember_model(row, Model::Mobile(body));
            if let Some(id) = self.player
                && serial(row, "serial") == Some(id)
                && let Some(entry) = self.known.get_mut(&id)
                && entry.name.is_none()
            {
                entry.name = self.selected_name.get().cloned();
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
            self.properties.remove(&id);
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

    pub fn observe(&mut self, row: &mut View, opcode: u8, version: [u8; 4]) {
        match opcode {
            Opcode::MOBILE_INCOMING | Opcode::MOBILE_INCOMING_NEW => {
                // Older versions have a flat layout, modern 0x78 nests the mobile.
                if row.fields.contains_key("mobile") {
                    row.each("mobile", |mobile| {
                        self.mobile(mobile, version);
                        labels::packet(mobile, opcode);
                        self.describe(mobile, opcode);
                    });
                } else {
                    self.mobile(row, version);
                }
                row.each("equipment", |item| {
                    self.item(item, version);
                    self.describe(item, opcode);
                });
            }
            Opcode::LOGIN_CONFIRM => {
                self.player = serial(row, "serial");
                self.mobile(row, version);
            }
            Opcode::MOVE_REJECT | Opcode::SERVER_CHANGE => {
                self.position = row.id("x").zip(row.id("y"));
                if let Some(entry) = self.player.and_then(|id| self.known.get_mut(&id)) {
                    entry.position = world_position(row);
                }
            }
            // The acknowledgement alone does not include the new coordinates.
            Opcode::MOVE_ACK => self.position = None,
            Opcode::MOBILE_UPDATE | Opcode::MOBILE_MOVING | Opcode::MOBILE_MOVING_NEW => {
                self.mobile(row, version)
            }
            Opcode::MOBILE_NAME | Opcode::MOBILE_STATUS => {
                self.remember_name(row, row.text("name"))
            }
            Opcode::ASCII_MESSAGE
            | Opcode::UNICODE_MESSAGE
            | Opcode::LOCALIZED_MESSAGE
            | Opcode::LOCALIZED_AFFIX => {
                row.translate("localized_text_id", "text", "arguments");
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
            Opcode::EXTENDED_COMMAND if row.number("command") == Some(8) => {
                let map = row.number("map");
                if self.map.is_none() {
                    self.map = map;
                } else if self.map != map {
                    *self = Self {
                        player: self.player,
                        selected_name: self.selected_name.clone(),
                        map,
                        ..Self::default()
                    };
                }
            }
            _ => {}
        }
        self.describe(row, opcode);
        if opcode == Opcode::MOBILE_ANIMATION {
            labels::animation(row);
        }
    }
}

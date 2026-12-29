//! Add context to the JSON view only. Raw fields and offsets remain wire data.
mod catalog;
mod cliloc;
pub mod labels;
pub mod masks;
mod objects;
mod properties;
mod sounds;
pub(super) mod spells;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use serde_json::{Map, Value};
use tokio::sync::RwLock;

use crate::client::{CtxMap, MetadataValue, ObjectSource, Packet, PacketType};
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::opcodes::Opcode;

pub use catalog::{Catalog, CatalogLoad};
pub(super) use objects::FIRST_ITEM;
use objects::{ObjectChanges, Objects};

/// Combines the session's last known objects with shared client data for JSON labels.
#[derive(Default)]
pub struct Inspector {
    objects: Objects,
    catalog: Arc<Catalog>,
    loading: Option<CatalogLoad>,
}

impl Inspector {
    pub(super) fn lookup(ctx: &CtxMap, id: u64) -> Option<(crate::client::ObjectRow, Value)> {
        let inspector = ctx.get::<Self>()?;
        let id = id.try_into().ok()?;
        let catalog = inspector.catalog();
        Some((
            inspector.objects.row(id, catalog)?,
            inspector.objects.inspect(id, catalog)?,
        ))
    }

    pub fn source() -> ObjectSource {
        ObjectSource {
            type_label: |key, value| {
                matches!(key, "object_type" | "object_type_name").then_some(value)
            },
            is_id: |field, id| {
                (1..0x8000_0000).contains(&id)
                    && matches!(
                        field,
                        "serial"
                            | "serials"
                            | "source"
                            | "target"
                            | "attacker"
                            | "defender"
                            | "player"
                            | "mobile"
                            | "vendor"
                            | "corpse"
                            | "follower"
                            | "owner"
                            | "container"
                            | "local_container"
                            | "remote_container"
                            | "item"
                            | "spellbook"
                            | "parent"
                    )
            },
            list: |ctx| {
                ctx.get::<Self>()
                    .map(|s| s.objects.list(s.catalog()))
                    .unwrap_or_default()
            },
            inspect: |ctx, id| {
                let inspector = ctx.get::<Self>()?;
                inspector
                    .objects
                    .inspect(id.try_into().ok()?, inspector.catalog())
            },
        }
    }

    #[cfg(any(test, feature = "recording", feature = "replay"))]
    pub fn new(catalog: Arc<Catalog>) -> Self {
        Self {
            objects: Objects::default(),
            catalog,
            loading: None,
        }
    }

    pub fn loading(catalog: CatalogLoad) -> Self {
        Self {
            loading: Some(catalog),
            ..Self::default()
        }
    }

    fn catalog(&self) -> &Catalog {
        self.loading
            .as_ref()
            .and_then(CatalogLoad::get)
            .unwrap_or(&self.catalog)
    }

    pub fn next_query(&mut self, config: &Config) -> anyhow::Result<Option<Packet>> {
        self.objects.next_query(config)
    }

    #[cfg(any(feature = "recording", feature = "replay"))]
    pub fn selected_character(&self) -> Option<&str> {
        self.objects.selected_character()
    }

    pub fn select_character(&mut self, name: String) {
        self.objects.select_character(name);
    }

    pub fn apply(&mut self, changes: ObjectChanges) {
        self.objects.apply(changes);
    }

    pub async fn annotate_incoming(
        context: &RwLock<CtxMap>,
        packet: &mut Packet,
        config: &Config,
    ) -> anyhow::Result<Option<ObjectChanges>> {
        let opcode = u8::try_from(&packet.metadata.opcode)?;
        let pending = {
            let ctx = context.read().await;
            let Some(inspector) = ctx.get::<Self>() else {
                // The login connection can receive game packets before a world exists.
                // Decode their labels without retaining objects or queuing queries.
                Self::default().annotate(packet, config)?;
                return Ok(None);
            };
            let Some(pending) = inspector
                .loading
                .as_ref()
                .and_then(|load| load.pending(packet, opcode))
            else {
                return inspector.annotate(packet, config);
            };
            pending
        };
        pending.await;
        let ctx = context.read().await;
        let Some(inspector) = ctx.get::<Self>() else {
            return Ok(None);
        };
        inspector.annotate(packet, config)
    }

    pub fn annotate(
        &self,
        packet: &mut Packet,
        config: &Config,
    ) -> anyhow::Result<Option<ObjectChanges>> {
        let opcode = u8::try_from(&packet.metadata.opcode)?;

        // Dialog serials belong to the UI and may overlap with world serials.
        // Opaque payloads and protocol messages without world data can be large.
        if packet.metadata.offsets_info.is_empty()
            || matches!(
                opcode,
                Opcode::CUSTOM_HOUSE
                    | Opcode::COMPRESSED_GUMP
                    | Opcode::DISPLAY_GUMP
                    | Opcode::GUMP_RESPONSE
                    | Opcode::OPEN_MENU
                    | Opcode::MENU_RESPONSE
                    | Opcode::CHARACTER_TRANSFER
                    | Opcode::CONFIGURATION_FILE
            )
        {
            return Ok(None);
        }

        let mut fields: Map<String, Value> = serde_json::from_str(&packet.content.json)?;
        let mut row = View {
            fields: &mut fields,
            offsets: &mut packet.metadata.offsets_info,
            bits: &mut packet.metadata.bit_ranges,
            prefix: String::new(),
            catalog: self.catalog(),
        };
        let changes = if packet.metadata.packet_type == PacketType::Outgoing {
            self.objects.describe_request(&mut row);
            None
        } else {
            row.colors();
            labels::packet(&mut row, opcode);
            self.objects.observe(&mut row, opcode, config.game.version)
        };
        packet.metadata.msb_first = !packet.metadata.bit_ranges.is_empty();
        packet.content.json = serde_json::to_string(&fields)?;

        Ok(changes)
    }
}

struct View<'a> {
    fields: &'a mut Map<String, Value>,
    offsets: &'a mut HashMap<String, MetadataValue>,
    bits: &'a mut HashMap<String, Range<usize>>,
    prefix: String,
    catalog: &'a Catalog,
}

impl View<'_> {
    fn number(&self, key: &str) -> Option<u32> {
        self.fields.get(key)?.as_u64()?.try_into().ok()
    }

    fn id(&self, key: &str) -> Option<u16> {
        self.number(key)?.try_into().ok()
    }

    fn text(&self, key: &str) -> Option<&str> {
        self.fields.get(key)?.as_str()
    }

    // Session context has no bytes in this packet. Preserve any wire field
    // (and its existing highlight) with the same name.
    fn info(&mut self, after: &str, key: &str, value: impl Into<Value>) -> bool {
        if self.fields.contains_key(key) {
            return false;
        }
        let Some(index) = self.fields.keys().position(|k| k == after) else {
            return false;
        };
        self.fields
            .shift_insert(index + 1, key.to_owned(), value.into());
        true
    }

    // Labels decoded directly from this packet share their source's byte span.
    fn add(&mut self, source: &str, key: &str, value: impl Into<Value>) {
        if self.info(source, key, value)
            && let Some(span) = self
                .offsets
                .get(&format!("{}{source}", self.prefix))
                .cloned()
        {
            let path = format!("{}{key}", self.prefix);
            if let Some(bits) = self.bits.get(&format!("{}{source}", self.prefix)).cloned() {
                self.bits.insert(path.clone(), bits);
            }
            if let Some(items) = self.fields[key].as_array() {
                for i in 0..items.len() {
                    self.offsets.insert(format!("{path}/{i}"), span.clone());
                }
            }
            self.offsets.insert(path, span);
        }
    }

    fn colors(&mut self) {
        for key in [
            "hue",
            "skin_hue",
            "hair_hue",
            "beard_hue",
            "shirt_hue",
            "pants_hue",
        ] {
            if let Some(value) = self.id(key) {
                self.add(key, &format!("{key}_name"), self.catalog.hue(value));
            }
        }
        for key in [
            "mobile",
            "equipment",
            "item",
            "items",
            "entries",
            "appearance",
        ] {
            if self.fields.contains_key(key) {
                self.each(key, |row| row.colors());
            }
        }
    }

    fn label(&mut self, key: &str, names: &[&str]) {
        if let Some(index) = self.number(key)
            && let Some(&name) = names.get(index as usize)
        {
            self.add(key, &format!("{key}_name"), name);
        }
    }

    fn mask(&mut self, key: &str, bits: &[(u64, &str)]) {
        if let Some(value) = self.number(key)
            && let Some(span) = self.offsets.get(&format!("{}{key}", self.prefix))
        {
            self.fields[key] = masks::format(value.into(), span.size, bits).into();
        }
    }

    fn boolean(&mut self, key: &str) {
        if let Some(value @ (0 | 1 | 255)) = self.number(key) {
            self.fields[key] = (value != 0).into();
        }
    }

    fn translate(&mut self, key: &str, label: &str, args: &str) {
        if let Some(id) = self.number(key)
            && let Some(text) = self
                .catalog
                .cliloc()
                .format(id, self.text(args).unwrap_or_default())
        {
            self.add(key, label, text);
        }
    }

    fn each(&mut self, key: &str, mut visit: impl FnMut(&mut View)) {
        let Some(value) = self.fields.get_mut(key) else {
            return;
        };
        let mut child = |value: &mut Value, prefix| {
            if let Some(fields) = value.as_object_mut() {
                visit(&mut View {
                    fields,
                    offsets: self.offsets,
                    bits: self.bits,
                    prefix,
                    catalog: self.catalog,
                });
            }
        };
        if let Some(items) = value.as_array_mut() {
            for (i, item) in items.iter_mut().enumerate() {
                child(item, format!("{}{key}/{i}/", self.prefix));
            }
        } else {
            child(value, format!("{}{key}/", self.prefix));
        }
    }
}

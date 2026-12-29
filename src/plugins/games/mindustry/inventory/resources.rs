use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::client::prelude::ObjectRow;
use crate::plugins::games::mindustry::objects::building_id;
use crate::plugins::games::mindustry::world::World;

// A stack belongs to a tile and a content type. Neither ItemModule nor ConveyorBuild
// assigns a persistent ID to a moving piece of ore. Never use a belt slot as identity.
#[derive(Clone, Copy)]
pub enum Resource {
    Item,
    Liquid,
}

use Resource::{Item, Liquid};

impl Resource {
    pub fn list(self) -> &'static str {
        match self {
            Item => "items",
            Liquid => "liquids",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Item => "item",
            Liquid => "liquid",
        }
    }

    fn kind(self) -> &'static str {
        match self {
            Item => "ItemStack",
            Liquid => "LiquidStack",
        }
    }

    pub fn source(self) -> &'static str {
        match self {
            Item => "items_source",
            Liquid => "liquids_source",
        }
    }

    // Local namespace above Groups.sync, building and team IDs. Bits 16..47 hold
    // Point2.pack(x, y), and the low 16 bits hold the map's content ID.
    fn id(self, tile: u32, content: u16) -> u64 {
        let tag = match self {
            Item => 1,
            Liquid => 2,
        };
        (tag << 48) | (u64::from(tile) << 16) | u64::from(content)
    }

    fn stacks(self, row: &Value) -> &Value {
        match self {
            Item if row["total_items"].is_array() => &row["total_items"],
            _ => &row[self.list()],
        }
    }

    fn entries(self, row: &Value) -> impl Iterator<Item = (u16, &Value)> {
        self.stacks(row)
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(move |stack| {
                let code = u16::try_from(stack[self.key()].as_u64()?).ok()?;
                (stack["amount"].as_f64()? > 0.0).then_some((code, stack))
            })
    }

    fn label(self, stack: &Value) -> String {
        let name = stack["name"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| format!("{} #{}", self.key(), stack[self.key()]));
        let amount = stack["amount"].as_f64().unwrap_or_default();
        match self {
            Item => format!("{name} ×{}", stack["amount"]),
            Liquid if amount < 0.01 => format!("{name} <0.01"),
            Liquid => format!("{name} {amount:.2}"),
        }
    }
}

pub fn owner(id: u64) -> Option<u64> {
    matches!(id >> 48, 1 | 2).then(|| building_id((id >> 16) as u32))
}

pub fn inspect(world: &World, id: u64) -> Option<Value> {
    let parent = owner(id)?;
    let building = world.objects.get(&parent)?;
    let resource = if id >> 48 == 1 { Item } else { Liquid };
    let (code, entry) = resource
        .entries(building)
        .find(|(code, _)| *code == id as u16)?;
    let tile = parent as u32;
    Some(json!({
        "name":entry["name"], "kind":resource.kind(), "object_id":id,
        "amount":entry["amount"], (resource.key()):code,
        "building_name":building["name"], "building_id":parent, "team":building["team"],
        "tile_x":tile >> 16, "tile_y":tile & 0xffff, "tile":tile,
        "source":building[resource.source()],
    }))
}

pub fn list(rows: &mut Vec<ObjectRow>, building: &Value, parent: &mut ObjectRow) {
    let tile = parent.id as u32;
    let mut count = 0;
    for resource in [Item, Liquid] {
        for (code, stack) in resource.entries(building) {
            let label = resource.label(stack);
            rows.push(ObjectRow {
                id: resource.id(tile, code),
                kind: resource.kind(),
                name: format!(
                    "{label} · {} ({}, {})",
                    building["name"].as_str().unwrap_or("Building"),
                    tile >> 16,
                    tile & 0xffff
                ),
                position: parent.position,
            });
            count += 1;
            if count <= 3 {
                parent.name.push_str(if count == 1 { " · " } else { ", " });
                parent.name.push_str(&label);
            }
        }
    }
    if count > 3 {
        parent.name.push_str(&format!(" +{}", count - 3));
    } else if count == 0 && (Item.stacks(building).is_array() || Liquid.stacks(building).is_array())
    {
        parent.name.push_str(" · empty");
    }
}

pub fn building_card(building: &Value) -> Value {
    let tile = building["object_id"].as_u64().unwrap_or_default() as u32;
    let mut card = json!({"tile_x":tile >> 16, "tile_y":tile & 0xffff});
    // Put inventory before the long list of generic Building.writeBase fields.
    for resource in [Item, Liquid] {
        let stacks = resource.stacks(building);
        if stacks.is_array() {
            card[resource.list()] = stacks.clone();
            card[resource.source()] = building[resource.source()].clone();
        }
    }
    if let (Some(card), Some(fields)) = (card.as_object_mut(), building.as_object()) {
        for (key, value) in fields {
            if key != "total_items" && !card.contains_key(key) {
                card.insert(key.clone(), value.clone());
            }
        }
    }
    card
}

pub fn snapshot(row: &mut Value, source: &'static str) {
    // Conveyor positions mirror the module's items. A bridge queue, in contrast,
    // holds additional items already taken out of its input module.
    if row["buffers"].is_array()
        || (row["belt"].is_array() && row["items"].as_array().is_none_or(Vec::is_empty))
    {
        aggregate(row);
    }
    for resource in [Item, Liquid] {
        if resource.stacks(row).is_array() {
            row[resource.source()] = source.into();
        }
    }
}

pub fn aggregate(row: &mut Value) {
    let mut stacks = BTreeMap::new();
    let module = row["items"].as_array().into_iter().flatten();
    let buffered = row["buffers"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|queue| queue["entries"].as_array().into_iter().flatten());
    let belt = row["belt"].as_array().into_iter().flatten();
    for entry in module.chain(buffered).chain(belt) {
        if let Some(id) = entry["item"].as_u64() {
            let (_, count) = stacks.entry(id).or_insert((&entry["name"], 0u64));
            *count += entry["amount"].as_u64().unwrap_or(1);
        }
    }
    row["total_items"] = Value::Array(
        stacks
            .into_iter()
            .map(|(item, (name, amount))| json!({"item":item,"name":name,"amount":amount}))
            .collect(),
    );
}

// Snapshot replacements and explicit clears also reference stacks that disappeared.
// Keep those IDs in the packet for history and filters, never in the next live list.
pub fn link(world: &World, row: &mut Value, replace: bool) {
    let removed = matches!(
        row["change"].as_str(),
        Some("destroyed" | "appeared" | "picked_up")
    );
    if !removed
        && ![Item, Liquid]
            .into_iter()
            .any(|r| r.stacks(row).is_array() || row[r.key()].is_number())
    {
        return;
    }
    let target = if row["kind"] == "Building" {
        &row["object_id"]
    } else {
        &row["building_id"]
    };
    let ids = target
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_else(|| std::slice::from_ref(target));
    let owners: Vec<_> = ids.iter().filter_map(Value::as_u64).collect();
    if owners.is_empty() {
        return;
    }
    for resource in [Item, Liquid] {
        let key = resource.key();
        let stacks = resource.stacks(row);
        if !stacks.is_array() && !row[key].is_number() && !removed {
            continue;
        }
        let mut refs = vec![];
        for &id in &owners {
            let tile = id as u32;
            if let Some(code) = row[key].as_u64().and_then(|code| u16::try_from(code).ok()) {
                refs.push(resource.id(tile, code));
            }
            if let Some(entries) = stacks.as_array() {
                for stack in entries {
                    if let Some(code) = stack[key]
                        .as_u64()
                        .and_then(|code| u16::try_from(code).ok())
                    {
                        refs.push(resource.id(tile, code));
                    }
                }
            }
            if (replace || removed)
                && let Some(previous) = world.objects.get(&id)
            {
                refs.extend(
                    resource
                        .entries(previous)
                        .map(|(code, _)| resource.id(tile, code)),
                );
            }
        }
        if !refs.is_empty() {
            refs.sort_unstable();
            refs.dedup();
            row[format!("{key}_stack_ids")] = json!(refs);
            row[format!("{key}_stack_kind")] = resource.kind().into();
        }
    }
}

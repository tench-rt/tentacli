use serde_json::{Value, json};

use super::building;
use super::inventory::resources;
use super::network::Live;
use super::payload;
use super::world::World;
use crate::client::prelude::*;

// Groups.sync shares one integer namespace across players, units and effects.
// Point2.pack and team numbers are independent IDs. Tag them above bit 31
// so e.g. a core at tile (0, 7) cannot alias entity 7 in filters or pin history.
pub(super) fn building_id(tile: u32) -> u64 {
    (1 << 32) | u64::from(tile)
}

pub(super) fn team_id(team: u8) -> u64 {
    (2 << 32) | u64::from(team)
}

pub(super) fn building(row: &mut Value, tile: u32) {
    row["object_id"] = building_id(tile).into();
    row["kind"] = "Building".into();
    // Tile.pos packs x first. Tile.worldx/worldy use 8 world units per tile.
    row["x"] = ((tile >> 16) * 8).into();
    row["y"] = ((tile & 0xffff) * 8).into();
}

pub(super) fn kind(value: &Value) -> Option<&'static str> {
    let name = value["kind"].as_str()?;
    [
        "Player", "Unit", "Building", "Team", "Fire", "Puddle", "Weather", "Label",
    ]
    .into_iter()
    .find(|&s| s == name)
}

fn is_id(field: &str, id: u64) -> bool {
    match field {
        "object_id" | "building_id" | "target_id" | "core_id" | "unit_id" => true,
        "item_stack_ids" | "liquid_stack_ids" => resources::owner(id).is_some(),
        // TypeIO.writeController writes the host player's ID as 0. Null entities use -1.
        "player_id" => id <= i32::MAX as u64,
        "builder_id" | "entity_id" | "unit_ids" => id > 0 && id <= i32::MAX as u64,
        _ => false,
    }
}

fn unit<'a>(world: &'a World, row: &'a Value) -> Option<&'a Value> {
    match row["kind"].as_str()? {
        "Unit" => Some(row),
        "Player" => world
            .objects
            .get(&row["unit_id"].as_u64()?)
            .filter(|unit| unit["kind"] == "Unit"),
        _ => None,
    }
}

pub(super) fn mining_label(target: &Value) -> String {
    let name = target["resource"]
        .as_str()
        .or_else(|| target["terrain"].as_str());
    match name {
        Some(name) => format!("mining {name}"),
        None => format!("mining at ({}, {})", target["tile_x"], target["tile_y"]),
    }
}

fn display_name(world: &World, row: &Value) -> String {
    let mut name = row["name"].as_str().unwrap_or_default().to_owned();
    if let Some(unit) = unit(world, row) {
        if let Some(target) = unit.get("mining") {
            name.push_str(" · ");
            name.push_str(&mining_label(target));
        }
        if let Some(item) = unit["item_name"].as_str() {
            name.push_str(&format!(" · carrying {item} ×{}", unit["amount"]));
        }
    }
    name
}

fn inspect(world: &World, id: u64) -> Option<Value> {
    if resources::owner(id).is_some() {
        return resources::inspect(world, id);
    }
    let row = world.objects.get(&id)?;
    if row["kind"] == "Building" {
        return Some(resources::building_card(row));
    }
    let Some(unit) = unit(world, row) else {
        return Some(row.clone());
    };
    // Resolve the player's current unit on every inspection. Control changes and hidden
    // units must not leave the previous target or inventory pinned to the player.
    let mut card = json!({});
    if let Some(target) = unit.get("mining") {
        card["mining"] = target.clone();
    }
    if unit["amount"].as_i64().is_some_and(|amount| amount > 0) {
        card["cargo"] =
            json!({"item":unit["item"], "name":unit["item_name"], "amount":unit["amount"]});
    }
    let fields = card.as_object_mut()?;
    fields.extend(row.as_object()?.clone());
    if row["kind"] == "Unit" && row["amount"] == 0 {
        fields.remove("item");
    }
    Some(card)
}

fn add_rows(rows: &mut Vec<ObjectRow>, world: &World, id: u64, row: &Value) {
    let Some(kind) = kind(row) else { return };
    let position = row["x"]
        .as_f64()
        .zip(row["y"].as_f64())
        .map(|(x, y)| [x as f32, y as f32, 0.0]);
    let mut object = ObjectRow {
        id,
        kind,
        name: display_name(world, row),
        position,
    };
    if kind == "Building" {
        resources::list(rows, row, &mut object);
    }
    rows.push(object);
}

// Historical inspection must not reprioritize live building requests.
pub(super) fn lookup(ctx: &CtxMap, id: u64) -> Option<(ObjectRow, Value)> {
    let world = ctx.get::<World>()?;
    let parent = resources::owner(id).unwrap_or(id);
    let mut rows = Vec::new();
    add_rows(&mut rows, world, parent, world.objects.get(&parent)?);
    let row = rows.into_iter().find(|r| r.id == id)?;
    Some((row, inspect(world, id)?))
}

pub(super) fn source() -> ObjectSource {
    ObjectSource {
        list: |ctx| {
            let Some(world) = ctx.get::<World>() else {
                return vec![];
            };
            let mut rows = Vec::with_capacity(world.objects.len());
            for (&id, row) in &world.objects {
                add_rows(&mut rows, world, id, row);
            }
            rows
        },
        inspect: |ctx, id| {
            let world = ctx.get::<World>()?;
            let parent = resources::owner(id).unwrap_or(id);
            if world.logistics.contains(&parent)
                && let Some(live) = ctx.get::<Live>()
            {
                live.requests.prioritize(parent);
            }
            inspect(world, id)
        },
        is_id,
        type_label: |key, value| {
            matches!(
                key,
                "kind"
                    | "target_kind"
                    | "unit_kind"
                    | "player_kind"
                    | "building_kind"
                    | "item_stack_kind"
                    | "liquid_stack_kind"
                    | "entity_kind"
            )
            .then_some(value)
        },
    }
}

// Resolve names and transitions while processing this packet. Activity must
// not consult a later state in which a tile has already been reused.
pub(super) fn observe(world: &World, row: &mut Value) {
    let Some(id) = row["object_id"].as_u64() else {
        return;
    };
    let previous = world.objects.get(&id);
    // A replacement may reuse a tile ID without sharing its old block type.
    // Only partial updates and references can borrow the previous name.
    if let Some(previous) = previous
        && row["change"] != "appeared"
        && (row["change"] == "destroyed"
            || row["block"].is_null()
            || row["block"] == previous["block"])
    {
        for key in ["name", "kind"] {
            if row[key].is_null() {
                row[key] = previous[key].clone();
            }
        }
    }
    if row["name"].as_str().is_none_or(|n| n.trim().is_empty()) {
        let label = match row["kind"].as_str() {
            Some("Building") => {
                let tile = id as u32;
                let block = row["block"]
                    .as_u64()
                    .map(|n| format!("Block {n}"))
                    .unwrap_or_else(|| "Building".into());
                format!("{block} at ({}, {})", tile >> 16, tile & 65535)
            }
            Some("Unit") if row["unit_type"].is_number() && row["team"].is_number() => format!(
                "Unit type {} · team {} · #{}",
                row["unit_type"], row["team"], id
            ),
            Some("Puddle") => format!(
                "{} spill at ({}, {})",
                world
                    .name(4, row["liquid"].as_u64().unwrap_or_default() as u16)
                    .unwrap_or("Liquid"),
                row["x"],
                row["y"]
            ),
            Some(kind) if row["x"].is_number() => {
                format!("{kind} at ({}, {}) · #{id}", row["x"], row["y"])
            }
            Some(kind) => format!("{kind} #{id}"),
            None => format!("Sync entity #{id}"),
        };
        row["name"] = json!(label);
    }
    if row["change"].is_null() {
        let unchanged = previous.is_some_and(|last| {
            row.as_object()
                .is_some_and(|fields| fields.iter().all(|(key, value)| last[key] == *value))
        });
        row["change"] = if unchanged {
            "unchanged"
        } else if previous.is_some() {
            "updated"
        } else {
            "appeared"
        }
        .into();
    }
    if row["change"] == "updated"
        && let Some(previous) = previous
    {
        // Keep the focus with the packet. Activity may be projected again
        // from the history archive after the object has changed or disappeared.
        if row.get("mining").is_some() && row["mining"] != previous["mining"] {
            row["changed_field"] = "mine_tile".into();
        } else if let Some(key) = [
            "mine_tile",
            "health",
            "team",
            "shooting",
            "amount",
            "item",
            "x",
            "y",
            "name",
            "shield",
            "rotation",
            "mouse_x",
            "mouse_y",
        ]
        .into_iter()
        .find(|key| row.get(*key).is_some() && row[*key] != previous[*key])
        {
            row["changed_field"] = key.into();
        } else {
            for (list, field) in [
                ("items", "amount"),
                ("liquids", "amount"),
                ("belt", "offset_y"),
            ] {
                if let Some(entries) = row[list].as_array()
                    && row[list] != previous[list]
                {
                    let path = entries
                        .iter()
                        .enumerate()
                        .find_map(|(i, entry)| (previous[list][i] != *entry).then_some(i));
                    row["changed_field"] = match path {
                        Some(i) => {
                            let old = &previous[list][i];
                            let new = &entries[i];
                            let column = match list {
                                "belt" if new["item"] != old["item"] => "item",
                                "belt" if new["offset_x"] != old["offset_x"] => "offset_x",
                                "items" if new["amount"] == old["amount"] => "item",
                                "liquids" if new["amount"] == old["amount"] => "liquid",
                                _ => field,
                            };
                            format!("{list}/{i}/{column}")
                        }
                        None => format!("{list}_count"),
                    }
                    .into();
                    break;
                }
            }
            if row["changed_field"].is_null()
                && let Some(buffers) = row["buffers"].as_array()
                && let Some((i, buffer)) = buffers
                    .iter()
                    .enumerate()
                    .find(|(i, b)| previous["buffers"][*i] != **b)
            {
                let key = if buffer["used"] != previous["buffers"][i]["used"] {
                    "used"
                } else {
                    "entries/0/item"
                };
                row["changed_field"] = format!("buffers/{i}/{key}").into();
            }
        }
    }
    if matches!(row["kind"].as_str(), Some("Building" | "Team")) {
        resources::link(world, row, true);
    }
}

pub(super) fn apply(world: &mut World, row: &Value) {
    let Some(id) = row["object_id"].as_u64() else {
        return;
    };
    if row["kind"] == "Unit"
        && row["stale"] != true
        && (row["payloads"].is_array()
            || matches!(
                row["change"].as_str(),
                Some("destroyed" | "left" | "hidden" | "picked_up")
            ))
    {
        payload::reconcile(world, id, row);
    }
    // A block snapshot confirms the drop even if every module is identical.
    if id >> 32 == 1
        && row["stale"] != true
        && row["modules"].is_number()
        && row["pending_carrier_id"].is_null()
        && let Some(Value::Object(previous)) = world.objects.get_mut(&id)
    {
        previous.remove("pending_carrier_id");
    }
    if row["change"] == "unchanged" {
        return;
    }
    if row["change"] == "picked_up" {
        payload::pickup(world, row, id);
    }
    if id >> 32 == 1 && matches!(row["change"].as_str(), Some("destroyed" | "picked_up")) {
        payload::clear_footprint(world, id);
    }
    if id >> 32 == 1
        && let Some(tile) = world.terrain.tile_mut(id as u32)
    {
        if matches!(row["change"].as_str(), Some("destroyed" | "picked_up")) {
            tile.block = 0;
        } else if let Some(block) = row["block"].as_u64() {
            tile.block = block as u16;
        }
    }
    if matches!(
        row["change"].as_str(),
        Some("destroyed" | "hidden" | "left" | "picked_up")
    ) {
        // UnitComp.handleSyncHidden and PayloadComp.pickup allow the ID to
        // return. Permanent removals also apply before the first snapshot.
        // Packed building IDs live outside the 32-bit Groups.sync namespace.
        if matches!(row["change"].as_str(), Some("destroyed" | "left"))
            && let Ok(sync_id) = u32::try_from(id)
        {
            world.retired.insert(sync_id);
        }
        world.objects.remove(&id);
        world.cores.remove(&id);
        world.logistics.remove(&id);
        return;
    }
    // A replacement on the same tile starts with its own fields.
    let mut snapshot = row.clone();
    if let Value::Object(ref mut data) = snapshot {
        data.remove("change");
        data.remove("changed_field");
        for key in [
            "item_stack_ids",
            "item_stack_kind",
            "liquid_stack_ids",
            "liquid_stack_kind",
        ] {
            data.remove(key);
        }
    }
    // Sync entities are complete replacements. Merging their old fields
    // would leave a previous player controller attached to an AI unit.
    if row["change"] == "updated"
        && row.get("class_id").is_none()
        && let Some(Value::Object(previous)) = world.objects.get_mut(&id)
        && let Value::Object(fields) = snapshot
    {
        // A fresh module can supersede fallback totals reconstructed from belt slots.
        if fields.contains_key("items") && !fields.contains_key("total_items") {
            previous.remove("total_items");
        }
        previous.extend(fields);
    } else {
        world.objects.insert(id, snapshot);
    }
    if id >> 32 == 1 && row.get("block").is_some() {
        let name = row["name"].as_str().unwrap_or_default();
        if building::is_core(name) {
            world.cores.insert(id);
        } else {
            world.cores.remove(&id);
        }
        if building::is_logistics(name) {
            world.logistics.insert(id);
        } else {
            world.logistics.remove(&id);
        }
    }
}

pub(super) fn update(rows: Vec<Value>) -> HandlerOutput {
    HandlerOutput::Requests(vec![Request::SetContext(Some(Box::new(move |ctx| {
        if let Some(world) = ctx.get_mut::<World>() {
            for row in &rows {
                apply(world, row);
            }
        }
    })))])
}

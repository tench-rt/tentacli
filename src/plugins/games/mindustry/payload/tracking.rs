use serde_json::{Value, json};
use std::collections::BTreeMap;

use super::footprint;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::inventory::resources;
use crate::plugins::games::mindustry::objects;
use crate::plugins::games::mindustry::world::World;

#[derive(Default)]
pub struct Drops(BTreeMap<u64, Vec<Pending>>);

struct Pending {
    id: u64,
    block: u16,
    slot: usize,
    retained: bool,
}

pub(super) struct Placement {
    pub row: Value,
    block: u16,
    center: u32,
}

fn push(world: &mut World, carrier: u64, cargo: Value) {
    let Some(unit) = world
        .objects
        .get_mut(&carrier)
        .filter(|unit| unit["kind"] == "Unit")
    else {
        return;
    };
    if !unit["payloads"].is_array() {
        unit["payloads"] = json!([]);
    }
    if let Some(payloads) = unit["payloads"].as_array_mut() {
        payloads.push(cargo);
        unit["payload_count"] = payloads.len().into();
    }
}

// Reliable pickup and drop calls may both precede the next UnitEntity.writeSync.
// Capture the building before the pickup removes its tile and inventory.
pub fn pickup(world: &mut World, row: &Value, id: u64) {
    let Some(carrier) = row["unit_id"].as_u64().filter(|&unit| unit != id) else {
        return;
    };
    let cargo = if row["kind"] == "Building" {
        let Some(mut item) = world.objects.get(&id).cloned() else {
            return;
        };
        if let Some(fields) = item.as_object_mut() {
            for field in ["object_id", "tile", "kind", "x", "y", "pending_carrier_id"] {
                fields.remove(field);
            }
        }
        item["tag"] = 1.into();
        item["present"] = 1.into();
        item
    } else {
        // A unit on top prevents the next drop from placing a building below it.
        json!({"present":1, "tag":0, "name":row["name"]})
    };
    push(world, carrier, cargo);
}

pub(super) fn take_stored(carrier: u32, tile: u32) -> HandlerOutput {
    HandlerOutput::Requests(vec![Request::SetContext(Some(Box::new(move |ctx| {
        let Some(world) = ctx.get_mut::<World>() else {
            return;
        };
        let Some(holder) = world.objects.get_mut(&objects::building_id(tile)) else {
            return;
        };
        if holder["payload"]["present"] == 1 {
            let cargo = holder["payload"].take();
            holder["payload"] = json!({"present":0});
            push(world, u64::from(carrier), cargo);
        }
    })))])
}

pub(super) fn predict(world: &World, carrier: u64, x: f32, y: f32) -> Option<Placement> {
    // PayloadComp.dropLastPayload uses the top of the stack. A UnitPayload
    // receives a fresh ID from the server, so only place BuildPayload here.
    let cargo = world.objects.get(&carrier)?["payloads"]
        .as_array()?
        .last()?;
    if cargo["tag"] != 1 || cargo["present"] != 1 {
        return None;
    }
    let block = u16::try_from(cargo["block"].as_u64()?).ok()?;
    let name = world.name(1, block)?;
    let center = footprint::vacant(&world.terrain, name, x, y)?;
    if world.objects.contains_key(&objects::building_id(center)) {
        return None;
    }
    let mut row = cargo.clone();
    let fields = row.as_object_mut()?;
    fields.remove("tag");
    fields.remove("present");
    row["name"] = name.into();
    row["tile"] = center.into();
    row["change"] = "appeared".into();
    row["pending_carrier_id"] = carrier.into();
    objects::building(&mut row, center);
    resources::snapshot(&mut row, "PAYLOAD_DROPPED");
    objects::observe(world, &mut row);
    Some(Placement { row, block, center })
}

pub(super) fn place(carrier: u64, placement: Placement) -> HandlerOutput {
    let Placement { row, block, center } = placement;
    HandlerOutput::Requests(vec![Request::SetContext(Some(Box::new(move |ctx| {
        let Some(world) = ctx.get_mut::<World>() else {
            return;
        };
        let Some(unit) = world.objects.get_mut(&carrier) else {
            return;
        };
        let Some(payloads) = unit["payloads"].as_array_mut() else {
            return;
        };
        let Some(cargo) = payloads.last() else { return };
        if cargo["block"] != row["block"] {
            return;
        }
        payloads.pop();
        let slot = payloads.len();
        unit["payload_count"] = slot.into();
        let id = objects::building_id(center);
        let size = footprint::size(row["name"].as_str().unwrap_or_default());
        for pos in footprint::cells(&world.terrain, center, size) {
            if let Some(tile) = world.terrain.tile_mut(pos) {
                tile.block = block;
            }
        }
        world.drops.0.entry(carrier).or_default().push(Pending {
            id,
            block,
            slot,
            retained: false,
        });
        objects::apply(world, &row);
    })))])
}

// InputHandler.payloadDropped sends a drop attempt. There is no success bit.
// Let a real block snapshot or another placement win over a carrier correction.
pub fn reconcile(world: &mut World, carrier: u64, row: &Value) {
    let Some(pending) = world.drops.0.remove(&carrier) else {
        return;
    };
    for mut drop in pending {
        let Some(building) = world.objects.get_mut(&drop.id) else {
            continue;
        };
        if building["pending_carrier_id"] != carrier || building["block"] != drop.block {
            continue;
        }
        if row["payloads"][drop.slot]["block"] == drop.block {
            // One UDP snapshot may predate the reliable drop. Locally require
            // two observations of the retained cargo before undoing the placement.
            if drop.retained {
                objects::apply(world, &json!({"object_id":drop.id,"change":"destroyed"}));
            } else {
                drop.retained = true;
                world.drops.0.entry(carrier).or_default().push(drop);
            }
        } else if let Some(fields) = building.as_object_mut() {
            fields.remove("pending_carrier_id");
        }
    }
}

pub fn clear_footprint(world: &mut World, id: u64) {
    let Some(old) = world.objects.get(&id) else {
        return;
    };
    let Some(block) = old["block"].as_u64() else {
        return;
    };
    let size = footprint::size(old["name"].as_str().unwrap_or_default());
    if size > 1 {
        for pos in footprint::cells(&world.terrain, id as u32, size) {
            if !world.objects.contains_key(&objects::building_id(pos))
                && let Some(tile) = world.terrain.tile_mut(pos)
                && u64::from(tile.block) == block
            {
                tile.block = 0;
            }
        }
    }
}

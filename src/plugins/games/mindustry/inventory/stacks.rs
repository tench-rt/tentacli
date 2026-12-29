use anyhow::Context;
use serde_json::{Value, json};

use super::resources::Resource;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;
use crate::plugins::games::mindustry::objects;
use crate::plugins::games::mindustry::opcodes::Opcode;
use crate::plugins::games::mindustry::world::World;

// Only assignments are authoritative. Transfer effects are animations and
// must not be added a second time to an already synchronized inventory.
fn update(op: u8, world: &World, row: &Value) -> Option<HandlerOutput> {
    let resource = match op {
        Opcode::SET_ITEM | Opcode::SET_ITEMS | Opcode::CLEAR_ITEMS | Opcode::SET_TILE_ITEMS => {
            Resource::Item
        }
        Opcode::SET_LIQUID
        | Opcode::SET_LIQUIDS
        | Opcode::CLEAR_LIQUIDS
        | Opcode::SET_TILE_LIQUIDS => Resource::Liquid,
        _ => return None,
    };
    let (list, key) = (resource.list(), resource.key());
    let ids = row["building_id"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_else(|| std::slice::from_ref(&row["building_id"]));
    let mut updates = vec![];
    for id in ids.iter().filter_map(Value::as_u64) {
        let Some(object) = world.objects.get(&id) else {
            continue;
        };
        let mut stacks = object[list].as_array().cloned().unwrap_or_default();
        if matches!(op, Opcode::CLEAR_ITEMS | Opcode::CLEAR_LIQUIDS) {
            stacks.clear();
        } else {
            let entries = row[list]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_else(|| std::slice::from_ref(row));
            for stack in entries {
                stacks.retain(|s| s[key] != stack[key]);
                if stack["amount"].as_f64().unwrap_or_default() > 0.0 {
                    let name = stack[key]
                        .as_u64()
                        .and_then(|id| world.name(if key == "item" { 0 } else { 4 }, id as u16));
                    stacks.push(json!({(key):stack[key],"amount":stack["amount"],"name":name}));
                }
            }
        }
        let source = Opcode::get_opcode_name(op);
        let mut update = json!({"object_id":id,"change":"updated",
            (format!("{list}_count")):stacks.len(), (list):stacks,(resource.source()):source});
        if key == "item" && object.get("belt").is_some() {
            // Module edits have no conveyor offsets. Discard positions from the older snapshot.
            update["belt"] = Value::Null;
            update["belt_count"] = Value::Null;
            update["total_items"] = Value::Null;
        }
        if key == "item" && object["buffers"].is_array() {
            update["buffers"] = object["buffers"].clone();
            super::resources::aggregate(&mut update);
        }
        updates.push(update);
    }
    (!updates.is_empty()).then(|| objects::update(updates))
}

pub(super) async fn apply(
    packet: &mut Packet,
    context: SharedContext,
) -> anyhow::Result<Vec<HandlerOutput>> {
    let PacketOpcode::U8(id) = packet.metadata.opcode else {
        return Ok(vec![]);
    };
    let ctx = context.read().await;
    let world = ctx.get::<World>().context("Missing Mindustry world")?;
    let row = decode::fields(packet, world, None)?;
    packet.set_json(serialize_packet_json(&row)?);
    Ok(update(id, world, &row).into_iter().collect())
}

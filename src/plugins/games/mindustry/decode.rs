//! Resolve content and participants at the instant an RPC is handled.

use anyhow::{Context, Result};
use serde_json::{Value, json};

use super::objects;
use super::opcodes::Opcode;
use super::world::World;
use crate::client::SharedContext;
use crate::client::prelude::*;

pub(super) async fn describe(
    packet: &mut Packet,
    context: SharedContext,
    object: Option<&str>,
) -> Result<Vec<HandlerOutput>> {
    let ctx = context.read().await;
    let world = ctx.get::<World>().context("Missing Mindustry world")?;
    let row = fields(packet, world, object)?;
    packet.set_json(serialize_packet_json(&row)?);
    Ok(vec![])
}

pub(super) async fn remove(
    packet: &mut Packet,
    context: SharedContext,
    key: &str,
    kind: &str,
    change: &str,
) -> Result<Vec<HandlerOutput>> {
    let ctx = context.read().await;
    let world = ctx.get::<World>().context("Missing Mindustry world")?;
    let mut row = fields(packet, world, None)?;
    // A pickup can reference both a carrier and its target. A null target
    // must not fall back to the carrier. Tag 1 references a block, not a unit.
    let Some(id) = row[key]
        .as_u64()
        .filter(|&id| kind != "Unit" || id <= u64::from(u32::MAX))
    else {
        packet.set_json(serialize_packet_json(&row)?);
        return Ok(vec![]);
    };
    row["object_id"] = id.into();
    row["kind"] = kind.into();
    row["change"] = change.into();
    objects::observe(world, &mut row);
    packet.set_json(serialize_packet_json(&row)?);
    Ok(vec![objects::update(vec![row])])
}

pub(super) fn fields(packet: &mut Packet, world: &World, object: Option<&str>) -> Result<Value> {
    let mut row: Value = serde_json::from_str(&packet.content.json)?;
    if let Some(key) = object {
        super::type_io::append(packet, &mut row, key, world)?;
    }
    identify(&mut row, world);
    let clear = match packet.metadata.opcode {
        PacketOpcode::U8(Opcode::CLEAR_ITEMS) => Some("items"),
        PacketOpcode::U8(Opcode::CLEAR_LIQUIDS) => Some("liquids"),
        _ => None,
    };
    if let Some(list) = clear {
        row[list] = json!([]);
    }
    super::inventory::resources::link(world, &mut row, clear.is_some());
    if let PacketOpcode::U8(id) = packet.metadata.opcode
        && let Some(meaning) = Opcode::meaning(id)
    {
        row["opcode_meaning"] = meaning.into();
    }
    // Keep extension data visible without pretending it belongs to the
    // final decoded field (e.g. a custom widget tree).
    let end = packet
        .metadata
        .offsets_info
        .values()
        .map(|m| m.offset + m.size)
        .max()
        .unwrap_or(0);
    if end < packet.content.body.len() {
        let size = packet.content.body.len() - end;
        row["extra_bytes"] = size.into();
        packet
            .metadata
            .offsets_info
            .insert("extra_bytes".into(), MetadataValue { offset: end, size });
    }
    Ok(row)
}

fn identify(row: &mut Value, world: &World) {
    for (field, kind) in [
        ("block", 1),
        ("item", 0),
        ("liquid", 4),
        ("unit_type", 6),
        ("weather", 7),
    ] {
        if let Some(index) = row[field].as_u64()
            && let Some(name) = world.name(kind, index as u16)
        {
            row[format!("{field}_name")] = name.into();
        }
    }
    if row["player_id"].as_u64().is_some() {
        row["player_kind"] = "Player".into();
    }
    if let Some(tile) = row["tile"].as_u64().filter(|v| *v < u64::from(u32::MAX)) {
        row["building_id"] = objects::building_id(tile as u32).into();
        row["building_kind"] = "Building".into();
    }
    if let Some(positions) = row["positions"].as_array() {
        let ids = positions
            .iter()
            .filter_map(Value::as_u64)
            .map(|p| objects::building_id(p as u32))
            .collect::<Vec<_>>();
        row["building_id"] = json!(ids);
        row["building_kind"] = "Building".into();
    }
    if row.get("unit_ids").is_some() {
        row["unit_kind"] = "Unit".into();
    }
    for (field, key, label) in [
        ("unit", "unit_id", "unit_kind"),
        ("target", "target_id", "target_kind"),
    ] {
        if let Some(id) = row[field]["id"].as_u64() {
            match row[field]["tag"].as_u64() {
                Some(1) => {
                    row[key] = objects::building_id(id as u32).into();
                    row[label] = "Building".into();
                }
                Some(2) => {
                    row[key] = id.into();
                    row[label] = "Unit".into();
                }
                _ => {}
            }
        }
    }
    for (key, name) in [
        ("player_id", "player_name"),
        ("unit_id", "unit_name"),
        ("building_id", "building_name"),
        ("target_id", "target_name"),
        ("entity_id", "entity_name"),
    ] {
        if let Some(id) = row[key].as_u64()
            && let Some(object) = world.objects.get(&id)
        {
            row[name] = object["name"].clone();
            if key == "entity_id" {
                row["entity_kind"] = object["kind"].clone();
            }
        }
    }
}

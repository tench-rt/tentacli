use anyhow::{Context, Result};
use serde_json::{Value, json};

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::objects;
use crate::plugins::games::mindustry::opcodes::Opcode;
use crate::plugins::games::mindustry::type_io;
use crate::plugins::games::mindustry::world::World;

// Tile.setTileBlocks and Tile.fillTileBlocks both call setBlock(block, team, 0).
// Even a same-type replacement gets a fresh inventory. SetTeams keeps the building.
pub fn tile_change(world: &World, tile: u32, block: Option<u16>, team: u8) -> Value {
    let mut row = json!({"tile":tile,"team":team});
    objects::building(&mut row, tile);
    match block {
        Some(0) => row["change"] = "destroyed".into(),
        Some(block) => {
            row["change"] = "appeared".into();
            row["block"] = block.into();
            row["name"] = json!(world.name(1, block));
        }
        None => {}
    }
    objects::observe(world, &mut row);
    row
}

pub(super) async fn batch(
    packet: &mut Packet,
    context: SharedContext,
    positions: Vec<u32>,
    block: Option<u16>,
    team: u8,
) -> Result<Vec<HandlerOutput>> {
    let ctx = context.read().await;
    let world = ctx.get::<World>().context("Missing Mindustry world")?;
    let mut data = json!({"team":team,"count":positions.len()});
    if let Some(block) = block {
        data["block"] = block.into();
    }
    let mut rows = Vec::with_capacity(positions.len());
    for (i, tile) in positions.into_iter().enumerate() {
        rows.push(tile_change(world, tile, block, team));
        if let Some(meta) = packet
            .metadata
            .offsets_info
            .remove(&format!("positions/{i}"))
        {
            packet
                .metadata
                .offsets_info
                .insert(format!("buildings/{i}/tile"), meta);
        }
    }
    data["buildings"] = json!(rows);
    packet.set_json(serialize_packet_json(&data)?);
    Ok(vec![objects::update(rows)])
}

pub(super) async fn change(
    packet: &mut Packet,
    context: SharedContext,
    tile: u32,
    block: Option<u16>,
    removed: bool,
) -> Result<Vec<HandlerOutput>> {
    let mut row: Value = serde_json::from_str(&packet.content.json)?;
    let ctx = context.read().await;
    let world = ctx.get::<World>().context("Missing Mindustry world")?;
    if matches!(
        packet.metadata.opcode,
        PacketOpcode::U8(Opcode::TILE_CONFIG | Opcode::CONSTRUCT_FINISH)
    ) {
        type_io::append(packet, &mut row, "config", world)?;
    }
    if tile == u32::MAX {
        packet.set_json(serialize_packet_json(&row)?);
        return Ok(vec![]);
    }
    objects::building(&mut row, tile);
    if removed {
        row["change"] = "destroyed".into();
    } else if let Some(block) = block {
        row["name"] = json!(world.name(1, block));
        row["change"] = "appeared".into();
    }
    if row["builder"]["tag"] == 2 {
        row["builder_id"] = row["builder"]["id"].clone();
        row["unit_kind"] = "Unit".into();
    }
    let player = row
        .as_object_mut()
        .and_then(|fields| fields.remove("player_id"));
    if row.get("config").is_some() {
        let block_name = block
            .and_then(|id| world.name(1, id))
            .or_else(|| world.objects.get(&objects::building_id(tile))?["name"].as_str());
        selection(&mut row, block_name);
    }
    objects::observe(world, &mut row);
    // The player issued this change but does not own the building.
    let update = objects::update(vec![row.clone()]);
    if let Some(player) = player {
        if player.as_u64().is_some() {
            row["player_kind"] = "Player".into();
        }
        row["player_id"] = player;
        row["changed_field"] = if row["config"]["content_id"].is_number() {
            "config/content_id"
        } else if packet.field_bits("config/value").is_some() {
            "config/value"
        } else {
            "config/tag"
        }
        .into();
    }
    packet.set_json(serialize_packet_json(&row)?);
    Ok(vec![update])
}

// Sorter, ItemSource and LiquidSource register a content class in config()
// and clear it on a null value. Keep the same fields as their map snapshot.
fn selection(row: &mut Value, block: Option<&str>) {
    let kind = match block {
        Some("item-source" | "sorter" | "inverted-sorter") => 0,
        Some("liquid-source") => 4,
        _ => return,
    };
    if row["config"]["tag"] == 0 {
        row["selection"] = (-1).into();
        row["selection_name"] = Value::Null;
    } else if row["config"]["tag"] == 5 && row["config"]["content_type"] == kind {
        row["selection"] = row["config"]["content_id"].clone();
        row["selection_name"] = row["config"]["name"].clone();
    }
}

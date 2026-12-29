use anyhow::{Result, ensure};
use binrw::BinRead;
use serde::Serialize;
use serde_json::{Value, json};

use crate::client::prelude::*;
use crate::plugins::games::mindustry::fields::Fields;
use crate::plugins::games::mindustry::state;
use crate::plugins::games::mindustry::unit;
use crate::plugins::games::mindustry::world::World;

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Base {
    // Current building hit points, before any subclass-specific state.
    health: f32,
    // Bit 7 announces the versioned format. The low seven bits hold block rotation, usually
    // 0..3 quarter turns.
    rotation_flags: u8,
    // Owning team ID. Buildings on the same team can share core item storage.
    team: u8,
    // Building.writeBase revision. Version 4 adds a team visibility word after the two
    // efficiency bytes.
    version: u8,
    // Whether the building is switched on. It can still lack power or inputs.
    enabled: u8,
    // Presence bits for optional state. The order below follows BuildingComp.moduleBitmask.
    modules: u8,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Liquid {
    // Liquid content ID inside the optional fluid module.
    liquid: u16,
    // Stored volume in game units. Fractional liquid amounts are preserved.
    amount: f32,
}

pub fn read_base(
    fields: &mut Fields<'_>,
    prefix: &str,
    row: &mut Value,
    world: &World,
    block: u16,
) -> Result<()> {
    // Building.writeBase sets bit 7 on the rotation and writes version 4 only
    // when the final fog-of-war visibility mask is present (otherwise 3).
    let base = fields.append::<Base>(prefix, row)?;
    ensure!(
        base.rotation_flags & 0x80 != 0 && matches!(base.version, 3 | 4),
        "Unsupported Mindustry building version"
    );

    row["rotation"] = (base.rotation_flags & 0x7f).into();
    row["name"] = json!(world.name(1, block));
    // Building.moduleBitmask orders items, power, liquids, time scale and
    // the disabling block. Bit 3 marks the old consume module and has no payload.
    if base.modules & 1 != 0 {
        row["items"] = state::items(fields, prefix, world)?;
        row["items_count"] = row["items"].as_array().map_or(0, Vec::len).into();
    }
    // Bit 1 adds packed power-link positions followed by PowerModule.status, the fractional
    // supply or battery charge.
    if base.modules & 2 != 0 {
        let count = u16::read_be(&mut fields.input)?;
        let mut links = vec![];
        for i in 0..count {
            links.push(fields.field::<u32>(&format!("{prefix}links/{i}"))?);
        }
        row["links"] = json!(links);
        row["power"] = fields.field::<f32>(&format!("{prefix}power"))?.into();
    }
    if base.modules & 4 != 0 {
        let mut liquids = vec![];
        let count = fields.field::<u16>(&format!("{prefix}liquids_count"))?;
        row["liquids_count"] = count.into();
        for i in 0..count {
            let liquid = fields.record::<Liquid>(&format!("{prefix}liquids/{i}/"))?;
            let mut item = serde_json::to_value(&liquid)?;
            item["name"] = json!(world.name(4, liquid.liquid));
            liquids.push(item);
        }
        row["liquids"] = Value::Array(liquids);
    }
    // Bit 4 adds a speed multiplier and the remaining time in ticks.
    if base.modules & 16 != 0 {
        row["time_scale"] = fields.field::<f32>(&format!("{prefix}time_scale"))?.into();
        row["duration"] = fields.field::<f32>(&format!("{prefix}duration"))?.into();
    }
    // Bit 5 identifies the last building that disabled this one by its packed tile.
    if base.modules & 32 != 0 {
        row["disabler"] = fields.field::<u32>(&format!("{prefix}disabler"))?.into();
    }
    // Both efficiencies are fractions scaled to 0..255.
    row["efficiency"] = fields.field::<u8>(&format!("{prefix}efficiency"))?.into();
    row["optional_efficiency"] = fields
        .field::<u8>(&format!("{prefix}optional_efficiency"))?
        .into();
    if base.version == 4 {
        row["visible_flags"] = fields
            .field::<u64>(&format!("{prefix}visible_flags"))?
            .into();
    }
    Ok(())
}

pub fn is_core(name: &str) -> bool {
    matches!(
        name,
        "core-shard"
            | "core-foundation"
            | "core-nucleus"
            | "core-bastion"
            | "core-citadel"
            | "core-acropolis"
    )
}

// These v160.9 classes inherit Building.write without a subclass payload.
// In particular, Conduit and LiquidRouter store all volumes in LiquidModule.
fn base_storage(name: &str) -> bool {
    matches!(
        name,
        "vault"
            | "container"
            | "reinforced-vault"
            | "reinforced-container"
            | "router"
            | "distributor"
            | "overflow-gate"
            | "underflow-gate"
            | "overflow-duct"
            | "underflow-duct"
            | "duct-bridge"
            | "conduit"
            | "pulse-conduit"
            | "plated-conduit"
            | "reinforced-conduit"
            | "liquid-router"
            | "liquid-container"
            | "liquid-tank"
            | "liquid-junction"
            | "reinforced-liquid-router"
            | "reinforced-liquid-container"
            | "reinforced-liquid-tank"
            | "reinforced-liquid-junction"
            | "reinforced-bridge-conduit"
            | "mechanical-pump"
            | "rotary-pump"
            | "impulse-pump"
            | "reinforced-pump"
    )
}

pub fn is_logistics(name: &str) -> bool {
    base_storage(name)
        || matches!(
            name,
            "conveyor"
                | "titanium-conveyor"
                | "armored-conveyor"
                | "plastanium-conveyor"
                | "surge-conveyor"
                | "duct"
                | "armored-duct"
                | "duct-router"
                | "surge-router"
                | "bridge-conveyor"
                | "phase-conveyor"
                | "bridge-conduit"
                | "phase-conduit"
                | "sorter"
                | "inverted-sorter"
                | "junction"
        )
}

// Subclass data follows Building.writeBase without a delimiter on the wire.
// SaveVersion map chunks have a length, so they can skip an unknown suffix.
// A live snapshot must stop here before it can mistake data for a new tile.
pub fn read_extra(
    fields: &mut Fields<'_>,
    prefix: &str,
    row: &mut Value,
    world: &World,
    block: u16,
    depth: u8,
) -> Result<bool> {
    let Some(name) = world.name(1, block) else {
        return Ok(false);
    };
    match name {
        name if is_core(name) => {
            command_position(fields, prefix, row)?;
        }
        name if base_storage(name) => {}
        "item-source" | "liquid-source" | "sorter" | "inverted-sorter" | "duct-router"
        | "surge-router" => {
            let item = fields.field::<i16>(&format!("{prefix}selection"))?;
            row["selection"] = item.into();
            row["selection_name"] =
                json!(world.name(if name == "liquid-source" { 4 } else { 0 }, item as u16));
        }
        "conveyor" | "titanium-conveyor" | "armored-conveyor" => {
            // ConveyorBuild.write stores local item offsets as signed bytes.
            let count = fields.field::<u32>(&format!("{prefix}belt_count"))?;
            ensure!(
                (count as usize) <= fields.remaining() / 4,
                "Truncated Mindustry conveyor"
            );
            row["belt_count"] = count.into();
            let mut items = vec![];
            for i in 0..count {
                let item = fields.record::<BeltItem>(&format!("{prefix}belt/{i}/"))?;
                let mut value = serde_json::to_value(&item)?;
                value["name"] = json!(world.name(0, item.item));
                items.push(value);
            }
            row["belt"] = Value::Array(items);
        }
        "plastanium-conveyor" | "surge-conveyor" => {
            row["link"] = fields.field::<i32>(&format!("{prefix}link"))?.into();
            row["cooldown"] = fields.field::<f32>(&format!("{prefix}cooldown"))?.into();
        }
        "junction" => {
            row["buffers"] = super::buffer::read(fields, prefix, world, true)?;
        }
        "phase-conveyor" | "bridge-conduit" | "phase-conduit" | "bridge-conveyor" => {
            // ItemBridgeBuild.write is also the prefix used by LiquidBridge.
            row["link"] = fields.field::<i32>(&format!("{prefix}link"))?.into();
            row["warmup"] = fields.field::<f32>(&format!("{prefix}warmup"))?.into();
            let count = fields.field::<u8>(&format!("{prefix}incoming_count"))?;
            row["incoming_count"] = count.into();
            let mut incoming = vec![];
            for i in 0..count {
                incoming.push(fields.field::<u32>(&format!("{prefix}incoming/{i}"))?);
            }
            row["incoming"] = json!(incoming);
            row["moved"] = fields.field::<u8>(&format!("{prefix}moved"))?.into();
            if name == "bridge-conveyor" {
                row["buffers"] = super::buffer::read(fields, prefix, world, false)?;
            }
        }
        "duct" | "armored-duct" => {
            row["receive_direction"] = fields
                .field::<u8>(&format!("{prefix}receive_direction"))?
                .into()
        }
        "mechanical-drill" | "pneumatic-drill" | "laser-drill" | "blast-drill" => {
            row["progress"] = fields.field::<f32>(&format!("{prefix}progress"))?.into();
            row["warmup"] = fields.field::<f32>(&format!("{prefix}warmup"))?.into();
        }
        "ground-factory"
        | "air-factory"
        | "naval-factory"
        | "additive-reconstructor"
        | "multiplicative-reconstructor"
        | "exponential-reconstructor"
        | "tetrative-reconstructor" => {
            // UnitFactory and Reconstructor extend PayloadBlock, which writes
            // the carried object before the current crafting progress.
            for field in ["payload_x", "payload_y", "payload_rotation"] {
                row[field] = fields.field::<f32>(&format!("{prefix}{field}"))?.into();
            }
            let Some(payload) = unit::payload(fields, &format!("{prefix}payload/"), world, depth)?
            else {
                return Ok(false);
            };
            row["payload"] = payload;
            row["progress"] = fields.field::<f32>(&format!("{prefix}progress"))?.into();
            if name.ends_with("-factory") {
                row["plan"] = fields.field::<i16>(&format!("{prefix}plan"))?.into();
            }
            command_position(fields, prefix, row)?;
            row["command"] = fields.field::<u8>(&format!("{prefix}command"))?.into();
        }
        "power-node"
        | "power-node-large"
        | "battery"
        | "battery-large"
        | "copper-wall"
        | "copper-wall-large"
        | "titanium-wall"
        | "titanium-wall-large"
        | "thorium-wall"
        | "thorium-wall-large" => {}
        _ => return Ok(false),
    }
    Ok(true)
}

fn command_position(fields: &mut Fields<'_>, prefix: &str, row: &mut Value) -> Result<()> {
    // TypeIO.writeVecNullable uses a pair of NaNs for no rally point.
    for field in ["command_x", "command_y"] {
        row[field] = fields.field::<f32>(&format!("{prefix}{field}"))?.into();
    }
    Ok(())
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct BeltItem {
    // Item content ID of this single conveyor entry.
    item: u16,
    // ConveyorBuild.write scales x by 127 and y by 255 with a -128 offset.
    offset_x: i8,
    // Progress along the conveyor. Recover the fraction with (raw + 128) / 255.
    offset_y: i8,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Remove {
    // Packed tile position (Point2.pack). X occupies the high 16 bits, Y the low 16.
    pub tile: u32,
}

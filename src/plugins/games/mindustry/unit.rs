//! Generated UnitEntity.writeSync and its class-specific fields, v160.9.

use anyhow::{Result, ensure};
use binrw::BinRead;
use serde::Serialize;
use serde_json::{Value, json};

use super::fields::Fields;
use super::objects::building_id;
use super::world::World;
use crate::client::prelude::*;

// TypeIO.writeUnit always emits a tag and four bytes. A controlled block
// uses Point2.pack instead of a Groups.sync entity ID.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Reference {
    // Tag 0 means no unit, 1 a controlled block by packed position and 2 a unit by sync ID.
    pub tag: u8,
    // The four bytes are always present, even when tag 0 makes their value irrelevant.
    pub id: u32,
}

impl Reference {
    pub fn identify(&self, row: &mut Value) {
        match self.tag {
            1 => {
                row["building_id"] = building_id(self.id).into();
                row["target_kind"] = "Building".into();
            }
            2 => {
                row["unit_id"] = self.id.into();
                row["unit_kind"] = "Unit".into();
            }
            _ => {}
        }
    }
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Abilities {
    // TypeIO.writeAbilities sends one data float for each ability in unit type order.
    ability_count: u8,
    // Ability-specific state such as a timer. The ability definition supplies its meaning.
    #[br(count = ability_count)]
    abilities: Vec<f32>,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Aim {
    // Point the unit is aiming at, in world coordinates.
    aim_x: f32,
    aim_y: f32,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Life {
    // Flight fraction. Zero is grounded, one is fully airborne.
    elevation: f32,
    // Numeric marker assigned by logic processors. Keep the double precision value intact.
    flag: f64,
    // Current hit points before applying the separate shield value.
    health: f32,
    // Unit-level fire intent. Individual weapon mounts also carry their own state.
    shooting: u8,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Mount {
    // TypeIO.writeMounts sets bit 0 to shoot and bit 1 to rotate this weapon.
    flags: u8,
    // Independent aim point for this mount in world coordinates.
    aim_x: f32,
    aim_y: f32,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Weapons {
    // Target of the mining beam. A packed (-1, -1) indicates no target.
    mine_tile: i32,
    // Number of weapon records, in mount order on this unit type.
    mount_count: u8,
    #[br(count = mount_count)]
    mounts: Vec<Mount>,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Cargo {
    // Facing angle in degrees around the unit center.
    rotation: f32,
    // Remaining shield points that absorb incoming damage.
    shield: f32,
    // True for a unit created by a core, such as a respawned player unit.
    spawned_by_core: u8,
    // Item content ID for the current map. TypeIO.writeItem reserves -1 for null.
    item: i16,
    // Quantity in the carried item stack.
    amount: i32,
    // Number of status entries. A dynamic status can append a variable set of modifiers.
    statuses_count: u32,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Status {
    // StatusEffect content ID. The dynamic effect is followed by a modifier mask.
    effect: u16,
    // Remaining duration in simulation ticks (60 per game second).
    time: f32,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Movement {
    // UnitType content ID identifies the model. The outer class ID chose this layout.
    unit_type: u16,
    // Whether the unit is actively updating its construction queue.
    update_building: u8,
    // Horizontal and vertical velocity on the map in world units per simulation tick.
    velocity_x: f32,
    velocity_y: f32,
    // World coordinates in simulation units. One tile spans eight units in v160.9.
    x: f32,
    y: f32,
}

// UnitEntity.write (saves and carried units) omits the aim point and starts
// with a revision. Entity snapshots use writeSync without this revision.
pub(super) fn read(
    fields: &mut Fields<'_>,
    prefix: &str,
    class: u8,
    world: &World,
    row: &mut Value,
    saved: bool,
    depth: u8,
) -> Result<bool> {
    if saved {
        let revision = fields.field::<u16>(&format!("{prefix}revision"))?;
        let expected = match class {
            2 | 3 | 4 | 20 | 24 => 9,
            5 => 7,
            36 | 39 => 3,
            43 | 45 | 46 => 2,
            49 => 0,
            _ => return Ok(false),
        };
        if revision != expected {
            return Ok(false);
        }
        row["revision"] = revision.into();
    }
    fields.append::<Abilities>(prefix, row)?;
    if !saved {
        fields.append::<Aim>(prefix, row)?;
    }
    if matches!(class, 4 | 17 | 19 | 32) {
        row["base_rotation"] = fields
            .field::<f32>(&format!("{prefix}base_rotation"))?
            .into();
    }
    if matches!(class, 36 | 49) {
        let tile = fields.field::<u32>(&format!("{prefix}building_tile"))?;
        row["building_tile"] = tile.into();
        if tile != u32::MAX {
            row["building_id"] = building_id(tile).into();
            row["target_kind"] = "Building".into();
        }
    }
    controller(fields, prefix, row)?;
    fields.append::<Life>(prefix, row)?;
    if class == 39 {
        row["lifetime"] = fields.field::<f32>(&format!("{prefix}lifetime"))?.into();
    }
    let weapons = fields.append::<Weapons>(prefix, row)?;
    if weapons.mine_tile != -1 {
        // MinerComp.update can offload straight into a core without filling the unit's stack.
        row["mining"] = world.mining_target(weapons.mine_tile as u32);
    }
    if matches!(class, 5 | 23 | 26 | 36) {
        let count = fields.field::<u32>(&format!("{prefix}payload_count"))?;
        row["payload_count"] = count.into();
        let mut payloads = vec![];
        for i in 0..count {
            let key = format!("{prefix}payloads/{i}/");
            let Some(payload) = payload(fields, &key, world, depth)? else {
                return Ok(false);
            };
            payloads.push(payload);
        }
        row["payloads"] = Value::Array(payloads);
    }
    plans(fields, prefix, world, row)?;
    let cargo = fields.append::<Cargo>(prefix, row)?;
    // An empty ItemStack may retain ID 0 (copper) even while mining lead.
    if cargo.amount > 0 && cargo.item >= 0 {
        row["item_name"] = json!(world.name(0, cargo.item as u16));
    }
    let mut statuses = vec![];
    for i in 0..cargo.statuses_count {
        let key = format!("{prefix}statuses/{i}/");
        let status = fields.record::<Status>(&key)?;
        let mut value = serde_json::to_value(&status)?;
        let name = world.name(5, status.effect);
        value["name"] = json!(name);
        // TypeIO.writeStatus packs only non-default multipliers for dynamic.
        if name == Some("dynamic") {
            let mask = fields.field::<u8>(&format!("{key}mask"))?;
            value["mask"] = mask.into();
            for (bit, field) in [
                "damage",
                "health",
                "speed",
                "reload",
                "build_speed",
                "drag",
                "armor",
            ]
            .iter()
            .enumerate()
            {
                if mask & (1 << bit) != 0 {
                    value[*field] = fields.field::<f32>(&format!("{key}{field}"))?.into();
                }
            }
        }
        statuses.push(value);
    }
    row["statuses"] = Value::Array(statuses);
    row["team"] = fields.field::<u8>(&format!("{prefix}team"))?.into();
    if class == 39 {
        row["time"] = fields.field::<f32>(&format!("{prefix}time"))?.into();
    }
    let movement = fields.append::<Movement>(prefix, row)?;
    row["name"] = json!(world.name(6, movement.unit_type));
    Ok(true)
}

// Payload.write has a presence flag followed by a byte selecting the unit
// or building save format. A carried unit does not have a live entity ID.
pub(super) fn payload(
    fields: &mut Fields<'_>,
    prefix: &str,
    world: &World,
    depth: u8,
) -> Result<Option<Value>> {
    if depth >= 8 {
        return Ok(None);
    } // Local nesting limit for untrusted save data.
    let present = fields.field::<u8>(&format!("{prefix}present"))?;
    let mut row = json!({"present":present});
    if present == 0 {
        return Ok(Some(row));
    }
    let tag = fields.field::<u8>(&format!("{prefix}tag"))?;
    row["tag"] = tag.into();
    match tag {
        0 => {
            let class = fields.field::<u8>(&format!("{prefix}class_id"))?;
            row["class_id"] = class.into();
            if !read(fields, prefix, class, world, &mut row, true, depth + 1)? {
                return Ok(None);
            }
        }
        1 => {
            let block = fields.field::<u16>(&format!("{prefix}block"))?;
            row["block"] = block.into();
            row["revision"] = fields.field::<u8>(&format!("{prefix}revision"))?.into();
            super::building::read_base(fields, prefix, &mut row, world, block)?;
            if !super::building::read_extra(fields, prefix, &mut row, world, block, depth + 1)? {
                return Ok(None);
            }
        }
        _ => return Ok(None),
    }
    Ok(Some(row))
}

fn controller(fields: &mut Fields<'_>, prefix: &str, row: &mut Value) -> Result<()> {
    // TypeIO.writeController in v160.9. Only command AI has a variable tail.
    let tag = fields.field::<u8>(&format!("{prefix}controller"))?;
    row["controller"] = tag.into();
    match tag {
        0 => {
            row["player_id"] = fields.field::<i32>(&format!("{prefix}player_id"))?.into();
            row["player_kind"] = "Player".into();
        }
        3 => {
            let tile = fields.field::<u32>(&format!("{prefix}logic_tile"))?;
            row["logic_tile"] = tile.into();
            row["building_id"] = building_id(tile).into();
            row["target_kind"] = "Building".into();
        }
        2 | 5 => {}
        9 => {
            let start = fields.pos();
            // The attack and position flags are independent. If both are set, the point
            // precedes the attack target (TypeIO.writeController).
            let attack = u8::read_be(&mut fields.input)? != 0;
            let position = u8::read_be(&mut fields.input)? != 0;
            if position {
                fields.take(8)?;
            }
            if attack {
                fields.take(5)?;
            }
            let command = u8::read_be(&mut fields.input)?;
            let count = u8::read_be(&mut fields.input)?;
            for _ in 0..count {
                // Queued targets use 0 for a building tile, 1 for a unit ID, 2 for a pair of
                // floats and 3 for an empty entry.
                let kind = u8::read_be(&mut fields.input)?;
                fields.take(match kind {
                    0 | 1 => 4,
                    2 => 8,
                    3 => 0,
                    _ => anyhow::bail!("Unknown command target {kind}"),
                })?;
            }
            let stances = u8::read_be(&mut fields.input)?;
            fields.take(usize::from(stances))?;
            fields.span(&format!("{prefix}command"), start);
            row["command"] = json!({"id":command,"queued":count,"attack":attack,"position":position,"stances":stances});
        }
        _ => anyhow::bail!("Unknown Mindustry controller {tag}"),
    }
    Ok(())
}

fn plans(fields: &mut Fields<'_>, prefix: &str, world: &World, row: &mut Value) -> Result<()> {
    // TypeIO.writePlansQueueNet uses -1 for no queue. Breaking plans end
    // immediately after the packed position, placement adds a typed config.
    let count = fields.field::<i32>(&format!("{prefix}plan_count"))?;
    ensure!(count >= -1, "Invalid build plan count");
    row["plan_count"] = count.into();
    let mut plans = vec![];
    for index in 0..count {
        let key = format!("{prefix}plans/{index}/");
        let breaking = fields.field::<u8>(&format!("{key}breaking"))?;
        let tile = fields.field::<u32>(&format!("{key}tile"))?;
        let mut plan = json!({"breaking":breaking,"tile":tile});
        if breaking == 0 {
            let block = fields.field::<u16>(&format!("{key}block"))?;
            plan["block"] = block.into();
            plan["block_name"] = json!(world.name(1, block));
            plan["rotation"] = fields.field::<u8>(&format!("{key}rotation"))?.into();
            plan["has_config"] = fields.field::<u8>(&format!("{key}has_config"))?.into();
            plan["config"] = super::type_io::read(fields, &format!("{key}config"), world)?;
        }
        plans.push(plan);
    }
    row["plans"] = Value::Array(plans);
    Ok(())
}

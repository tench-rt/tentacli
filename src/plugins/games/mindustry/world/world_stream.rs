use anyhow::{Result, ensure};
use async_trait::async_trait;
use binrw::{BinRead, BinWrite};
use serde::Serialize;
use serde_json::{Value, json};

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::building;
use crate::plugins::games::mindustry::entity;
use crate::plugins::games::mindustry::fields::{Fields, read_utf};
use crate::plugins::games::mindustry::inventory::resources;
use crate::plugins::games::mindustry::objects;
use crate::plugins::games::mindustry::opcodes::Opcode;
use crate::plugins::games::mindustry::type_io;
use crate::plugins::games::mindustry::unit;
use crate::plugins::games::mindustry::world::{Terrain, World};

// NetworkIO.writeWorld places the wave and time state between map tags
// and the local player. The next two longs seed the simulation.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct MapState {
    // Current wave number at the start of this transfer.
    wave: i32,
    // Time remaining before the next wave, in simulation ticks.
    wave_time: f32,
    // Fractional simulation tick since the beginning of this map.
    tick: f64,
    // Pair of longs used to restore GlobalVars.rand in NetworkIO.loadWorld.
    seed0: i64,
    seed1: i64,
    // Sync ID assigned to this connection. The saved player record immediately follows.
    player_id: i32,
}

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(CONNECT_CONFIRM)]
#[opcode(U8(Opcode::CONNECT_CONFIRM))]
#[bw(big)]
struct Confirm {}

fn replace(world: World) -> HandlerOutput {
    HandlerOutput::Requests(vec![Request::SetContext(Some(Box::new(move |ctx| {
        ctx.insert(world);
    })))])
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> Result<Vec<HandlerOutput>> {
        let world = parse(packet)?;
        Ok(vec![
            replace(world),
            HandlerOutput::Packets(vec![Confirm {}.pack()?]),
            HandlerOutput::Requests(vec![Request::Ready]),
        ])
    }
}

fn parse(packet: &mut Packet) -> Result<World> {
    let mut fields = Fields::new(&packet.content.body);
    let mut world = World::default();
    // SaveVersion.writeDataPatches v2 precedes the rules and map metadata.
    let version = u32::read_be(&mut fields.input)?;
    ensure!(
        version == 2,
        "Unknown Mindustry data patch version {version}"
    );
    for _ in 0..u32::read_be(&mut fields.input)? {
        let _kind = u8::read_be(&mut fields.input)?;
        let _path = read_utf(&mut fields.input)?;
        let size = if u8::read_be(&mut fields.input)? == 0 {
            32
        } else {
            u32::read_be(&mut fields.input)? as usize
        };
        fields.take(size)?;
    }
    let _rules = read_utf(&mut fields.input)?;
    let _locales = read_utf(&mut fields.input)?;
    let mut map_name = String::new();
    for _ in 0..u16::read_be(&mut fields.input)? {
        let key = read_utf(&mut fields.input)?;
        let start = fields.pos();
        let value = read_utf(&mut fields.input)?;
        if key == "name" {
            map_name = value;
            fields.span("map", start);
        }
    }
    let state = fields.record::<MapState>("")?;
    world.wave = Some(state.wave);
    world.player_id = u32::try_from(state.player_id).ok();
    let mut data = serde_json::to_value(&state)?;
    data["map"] = json!(map_name);

    // NetworkIO.writeWorld uses Player.write revision 2 here. Snapshot
    // players omit the revision and last_command bytes in Player.writeSync.
    let revision = fields.field::<u16>("player/revision")?;
    ensure!(
        revision == 2,
        "Unsupported Mindustry player revision {revision}"
    );
    let mut player = json!({"revision":revision,"object_id":state.player_id,"kind":"Player"});
    fields.append::<entity::Player>("player/", &mut player)?;
    player["last_command"] = fields.field::<u8>("player/last_command")?.into();
    let info = fields.append::<entity::PlayerState>("player/", &mut player)?;
    info.controlled.identify(&mut player);
    objects::observe(&world, &mut player);
    objects::apply(&mut world, &player);
    data["player"] = player;

    // ContentType ordinals are stable within this build. Actual item, unit
    // and block IDs are supplied by the server, not hardcoded client tables.
    for _ in 0..u8::read_be(&mut fields.input)? {
        let kind = u8::read_be(&mut fields.input)?;
        let mut names = vec![];
        for _ in 0..u16::read_be(&mut fields.input)? {
            names.push(read_utf(&mut fields.input)?);
        }
        world.content.insert(kind, names);
    }
    let width = fields.field::<u16>("width")?;
    let height = fields.field::<u16>("height")?;
    data["width"] = width.into();
    data["height"] = height.into();
    data["buildings"] = Value::Array(read_map(&mut fields, &mut world, width, height)?);
    if fields.remaining() > 0 {
        data["plans"] = Value::Array(read_plans(&mut fields, &world)?);
        data["entities"] = Value::Array(read_entities(&mut fields, &mut world)?);
    }
    data["remaining_save_bytes"] = fields.remaining().into();
    packet.set_offset_info(fields.offsets);
    packet.set_json(serialize_packet_json(&data)?);
    Ok(world)
}

fn read_map(
    fields: &mut Fields<'_>,
    world: &mut World,
    width: u16,
    height: u16,
) -> Result<Vec<Value>> {
    // SaveVersion.writeMap has two independent row-major RLE passes. A run
    // byte counts additional tiles. Only the center of a multi-tile block
    // carries a length-prefixed save chunk.
    let cells = u32::from(width) * u32::from(height);
    world.terrain = Terrain::read(fields, width, height)?;
    let mut rows = vec![];
    let mut index = 0;
    while index < cells {
        let first = index;
        let start = fields.pos();
        let block = u16::read_be(&mut fields.input)?;
        let flags = u8::read_be(&mut fields.input)?;
        if flags & 4 != 0 {
            fields.take(7)?;
        }
        if flags & 1 != 0 {
            if u8::read_be(&mut fields.input)? != 0 {
                let length = u32::read_be(&mut fields.input)? as usize;
                let prefix = format!("buildings/{}/", rows.len());
                let x = index % u32::from(width);
                let y = index / u32::from(width);
                let tile = x << 16 | y;
                let offset = fields.pos();
                let mut chunk = Fields::new(fields.take(length)?);
                let revision = chunk.field::<u8>(&format!("{prefix}revision"))?;
                let mut row = json!({"tile":tile,"block":block,"revision":revision});
                building::read_base(&mut chunk, &prefix, &mut row, world, block)?;
                objects::building(&mut row, tile);
                building::read_extra(&mut chunk, &prefix, &mut row, world, block, 0)?;
                resources::snapshot(&mut row, "WORLD_STREAM");
                row["extra_bytes"] = chunk.remaining().into();
                for (key, mut meta) in chunk.offsets {
                    meta.offset += offset;
                    fields.offsets.insert(key, meta);
                }
                fields.offsets.insert(
                    format!("{prefix}block"),
                    MetadataValue {
                        offset: start,
                        size: 2,
                    },
                );
                objects::observe(world, &mut row);
                objects::apply(world, &row);
                rows.push(row);
            }
        } else if flags & 4 == 0 {
            index += u32::from(u8::read_be(&mut fields.input)?);
        }
        index += 1;
        world.terrain.blocks(first, index, block)?;
    }
    Ok(rows)
}

// SaveVersion.writeTeamBlocks stores tile coordinates and rotation as
// separate shorts. Teams share one cursor after the custom class mapping.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct TeamPlan {
    // Tile coordinates of a planned rebuild. Each component is a separate signed short.
    x: i16,
    y: i16,
    // Planned orientation in quarter turns, stored here as a short.
    rotation: i16,
    // Planned block content index. A TypeIO configuration follows the plan fields.
    block: u16,
}

fn read_plans(fields: &mut Fields<'_>, world: &World) -> Result<Vec<Value>> {
    for _ in 0..u16::read_be(&mut fields.input)? {
        let _custom_class = u16::read_be(&mut fields.input)?;
        let _name = read_utf(&mut fields.input)?;
    }
    let mut plans = vec![];
    for _ in 0..u32::read_be(&mut fields.input)? {
        let team = u32::read_be(&mut fields.input)?;
        for _ in 0..u32::read_be(&mut fields.input)? {
            let prefix = format!("plans/{}/", plans.len());
            let plan = fields.record::<TeamPlan>(&prefix)?;
            let mut row = serde_json::to_value(&plan)?;
            row["team"] = team.into();
            row["block_name"] = json!(world.name(1, plan.block));
            row["config"] = type_io::read(fields, &format!("{prefix}config"), world)?;
            plans.push(row);
        }
    }
    Ok(plans)
}

// SaveVersion.writeWorldEntities delimits each record. Unknown or legacy
// revisions can be skipped without losing the next entity in the map.
pub fn read_entities(fields: &mut Fields<'_>, world: &mut World) -> Result<Vec<Value>> {
    let mut rows = vec![];
    for _ in 0..u32::read_be(&mut fields.input)? {
        let length = u32::read_be(&mut fields.input)? as usize;
        let offset = fields.pos();
        let data = fields.take(length)?;
        let mut chunk = Fields::new(data);
        let prefix = format!("entities/{}/", rows.len());
        // Save records reverse the class/ID order used by entity snapshots.
        let class = chunk.field::<u8>(&format!("{prefix}class_id"))?;
        let id = chunk.field::<u32>(&format!("{prefix}object_id"))?;
        if world.objects.contains_key(&u64::from(id)) {
            continue;
        }
        let mut row = json!({"object_id":id,"class_id":class});
        let kind = match class {
            10 | 13 | 14 | 35 => {
                let Some(kind) =
                    entity::read_saved_effect(&mut chunk, &prefix, class, world, &mut row)?
                else {
                    continue;
                };
                kind
            }
            2..=5 | 20 | 24 | 36 | 39 | 43 | 45 | 46 | 49 => {
                if !unit::read(&mut chunk, &prefix, class, world, &mut row, true, 0)? {
                    continue;
                }
                "Unit"
            }
            _ => continue,
        };
        row["kind"] = kind.into();
        for (key, mut meta) in chunk.offsets {
            meta.offset += offset;
            fields.offsets.insert(key, meta);
        }
        objects::observe(world, &mut row);
        objects::apply(world, &row);
        rows.push(row);
    }
    Ok(rows)
}

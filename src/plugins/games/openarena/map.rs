//! Local BSP metadata for objects seen on the wire. The map never adds
//! objects to the observer on its own.

use anyhow::{Context, Result, ensure};
use binrw::BinRead;
use md4::{Digest, Md4};
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::{Cursor, Read};

mod description;

use super::{items, world::Fields};

#[derive(Default)]
pub struct MapData {
    pub brushes: BTreeMap<u16, Brush>,
    item_counts: BTreeMap<(usize, [u32; 3]), i32>,
}

// Zero coordinates are omitted in the delta, including BSP values written as -0.
fn item_origin(point: [f32; 3]) -> [u32; 3] {
    point.map(|n| if n == 0.0 { 0 } else { n.to_bits() })
}

impl MapData {
    pub fn is_empty(&self) -> bool {
        self.brushes.is_empty() && self.item_counts.is_empty()
    }

    pub fn item_count(&self, index: usize, fields: &Fields) -> Option<i32> {
        if self.item_counts.is_empty() {
            return None;
        }
        // FinishSpawningItem drops trBase to the floor. The original BSP
        // origin remains in entityState.origin, including the original Z.
        let point = ["origin_x", "origin_y", "origin_z"]
            .map(|key| fields.get(key).and_then(Value::as_f64).unwrap_or_default() as f32);
        self.item_counts.get(&(index, item_origin(point))).copied()
    }
}

pub struct Brush {
    pub name: String,
    pub center: [f32; 3],
    pub details: Fields,
    bounds: Bounds,
}

impl Brush {
    // PM_CheckDuck uses a 30×30 standing hull, from -24 to +32 on Z.
    // Model bounds only approximate contact with the actual brush planes.
    pub fn overlaps_player(&self, point: [f32; 3], offset: [f32; 3]) -> bool {
        (0..3).all(|axis| {
            let p = point[axis] - offset[axis];
            p + [15., 15., 32.][axis] >= self.bounds.mins[axis]
                && p - [15., 15., 24.][axis] <= self.bounds.maxs[axis]
        })
    }
}

#[derive(BinRead)]
#[br(little)]
struct Lump {
    offset: u32,
    length: u32,
}

impl Lump {
    // Compressed PK3 entries are sequential. The two tables can occur in
    // either order, so retain only the portion of a chunk belonging to each.
    fn collect(&self, offset: usize, chunk: &[u8], output: &mut Vec<u8>) {
        let start = (self.offset as usize).saturating_sub(offset);
        let end = (self.offset as usize)
            .saturating_add(self.length as usize)
            .saturating_sub(offset);
        if let Some(bytes) = chunk.get(start..end.min(chunk.len())) {
            output.extend_from_slice(bytes);
        }
    }
}

// IBSP v46 stores the entity text in lump 0 and inline models in lump 7.
#[derive(BinRead)]
#[br(little, magic = b"IBSP\x2e\x00\x00\x00")]
struct Header {
    entities: Lump,
    #[br(pad_before = 6 * 8)]
    models: Lump,
}

#[derive(BinRead)]
#[br(little)]
struct Bounds {
    mins: [f32; 3],
    maxs: [f32; 3],
}

fn model_bounds(models: &[u8], index: u16) -> Option<Bounds> {
    // dmodel_t has two vec3 bounds followed by four 32-bit surface/brush indices.
    let start = usize::from(index) * 40;
    let bounds = Bounds::read(&mut Cursor::new(models.get(start..start + 40)?)).ok()?;
    (0..3)
        .all(|i| bounds.mins[i] <= bounds.maxs[i] && (bounds.mins[i] + bounds.maxs[i]).is_finite())
        .then_some(bounds)
}

type Entity<'a> = BTreeMap<&'a str, &'a str>;

fn origin(entity: &Entity) -> Option<[f32; 3]> {
    let mut xyz = entity.get("origin")?.split_ascii_whitespace();
    let mut next = || xyz.next()?.parse::<f32>().ok().filter(|v| v.is_finite());
    let point = [next()?, next()?, next()?];
    xyz.next().is_none().then_some(point)
}

fn quoted<'a>(input: &mut &'a str) -> Option<&'a str> {
    let (value, rest) = input.trim_start().strip_prefix('"')?.split_once('"')?;
    *input = rest;
    Some(value)
}

fn entities(mut text: &str) -> Option<Vec<Entity<'_>>> {
    let mut list = Vec::new();
    while let Some(mut body) = text.trim_start().strip_prefix('{') {
        let mut entity = Entity::new();
        while !body.trim_start().starts_with('}') {
            let key = quoted(&mut body)?;
            let value = quoted(&mut body)?;
            entity.insert(key, value);
        }
        if entity.contains_key("model")
            || entity.contains_key("origin")
            || entity.contains_key("targetname")
            || entity.contains_key("target")
        {
            list.push(entity);
        }
        text = body.trim_start().strip_prefix('}')?;
    }
    Some(list)
}

fn label(class: &str) -> &str {
    match class {
        "func_button" => "Button",
        "func_door" => "Door",
        "func_plat" => "Lift",
        "func_train" => "Moving platform",
        "func_bobbing" => "Bobbing platform",
        "func_rotating" => "Rotating brush",
        "func_pendulum" => "Pendulum",
        "func_static" => "Static brush",
        "trigger_teleport" => "Teleporter",
        "trigger_push" => "Jump pad",
        "trigger_hurt" => "Damage trigger",
        "trigger_multiple" => "Trigger",
        "trigger_always" => "Map start trigger",
        "func_timer" => "Timer",
        "path_corner" => "Waypoint",
        "target_give" => "Item dispenser",
        "target_remove_powerups" => "Powerup removal",
        "target_delay" => "Delayed trigger",
        "target_print" => "Message",
        "target_speaker" => "Speaker",
        "target_laser" => "Laser",
        "target_score" => "Score trigger",
        "target_teleporter" => "Teleport trigger",
        "target_relay" => "Relay",
        "target_kill" => "Kill trigger",
        "target_push" => "Launch trigger",
        "target_location" => "Location",
        "misc_portal_surface" => "Portal surface",
        "misc_portal_camera" => "Portal camera",
        "shooter_rocket" => "Rocket trap",
        "shooter_grenade" => "Grenade trap",
        "shooter_plasma" => "Plasma trap",
        "misc_teleporter_dest" => "Teleport exit",
        "target_position" => "Target",
        _ => class,
    }
}

fn name(entity: &Entity) -> String {
    let class = label(entity.get("classname").copied().unwrap_or("Brush"));
    match entity.get("model") {
        Some(model) => format!("{class} {model}"),
        None => class.into(),
    }
}

// Build both directions once. A single switch can control multiple doors.
type Links<'a> = BTreeMap<(&'a str, &'a str), Vec<&'a Entity<'a>>>;

fn links<'a>(entities: &'a [Entity<'a>]) -> Links<'a> {
    let mut links = Links::new();
    for entity in entities {
        for key in ["target", "targetname"] {
            if let Some(&id) = entity.get(key).filter(|id| !id.is_empty()) {
                links.entry((key, id)).or_default().push(entity);
            }
        }
    }
    links
}

fn link_name(entity: &Entity) -> Value {
    let mut text = name(entity);
    if let Some(message) = entity.get("message").filter(|s| !s.is_empty()) {
        text.push_str(&format!(" \"{message}\""));
    }
    if let Some(origin) = entity.get("origin") {
        text.push_str(&format!(" ({origin})"));
    }
    text.into()
}

pub fn read(mut file: impl Read, checksum: Option<i32>) -> Result<MapData> {
    // The first eight directory entries include both tables we need.
    let mut prefix = [0; 8 + 8 * 8];
    file.read_exact(&mut prefix)?;
    let header = Header::read(&mut Cursor::new(&prefix))?;
    // MAX_MAP_ENTSTRING and MAX_MAP_MODELS from the IBSP v46 limits.
    ensure!(
        header.entities.length <= 0x40000,
        "Oversized BSP entity text"
    );
    ensure!(
        header.models.length <= 0x400 * 40,
        "Oversized BSP model table"
    );
    let mut raw = Vec::with_capacity(header.entities.length as usize);
    let mut models = Vec::with_capacity(header.models.length as usize);
    let mut digest = checksum.map(|_| Md4::new_with_prefix(prefix));
    let mut offset = prefix.len();
    let mut chunk = [0; 16384];
    loop {
        let n = file.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        // Cap the work even for a PK3 with incorrect entry sizes.
        ensure!(offset + n <= 64 * 1024 * 1024, "Oversized BSP");
        if let Some(hash) = &mut digest {
            hash.update(&chunk[..n]);
        }
        header.entities.collect(offset, &chunk[..n], &mut raw);
        header.models.collect(offset, &chunk[..n], &mut models);
        offset += n;
    }
    ensure!(
        raw.len() == header.entities.length as usize
            && models.len() == header.models.length as usize,
        "Truncated BSP lump"
    );
    if let (Some(digest), Some(expected)) = (digest, checksum) {
        ensure!(
            super::pure::block_checksum(&digest.finalize()) == expected,
            "Different BSP revision"
        );
    }
    let text = String::from_utf8_lossy(&raw);
    let list = entities(&text).context("Invalid BSP entity text")?;
    let links = links(&list);
    let mut result = MapData::default();
    let has_counts = list.iter().any(|e| e.contains_key("count"));
    for entity in &list {
        let Some(&class) = entity.get("classname") else {
            continue;
        };
        if has_counts
            && let Some(index) = items::count_index(class)
            && let Some(point) = origin(entity)
        {
            // Different spawns may overlap. Only use an unambiguous override.
            let count = entity
                .get("count")
                .and_then(|n| n.parse().ok())
                .unwrap_or(0);
            result
                .item_counts
                .entry((index, item_origin(point)))
                .and_modify(|stored| *stored = 0)
                .or_insert(count);
        }
        let Some(model) = entity.get("model").and_then(|s| s.strip_prefix('*')) else {
            continue;
        };
        let Ok(index) = model.parse::<u16>() else {
            continue;
        };
        let Some(bounds) = model_bounds(&models, index) else {
            continue;
        };
        let center = std::array::from_fn(|i| (bounds.mins[i] + bounds.maxs[i]) * 0.5);
        let mut details = Fields::new();
        let related = |key, other| {
            entity
                .get(key)
                .and_then(|id| links.get(&(other, *id)))
                .map(Vec::as_slice)
                .unwrap_or_default()
        };
        let targets = related("target", "targetname");
        let sources = related("targetname", "target");
        details.insert("map_class".into(), class.into());
        description::annotate(&mut details, entity, class, targets, sources);
        // Keep authored text distinct from the inferred behavior of the brush.
        for (key, field) in [
            ("message", "map_message"),
            ("description", "map_description"),
        ] {
            if let Some(&value) = entity.get(key).filter(|s| !s.is_empty()) {
                details.insert(field.into(), value.into());
            }
        }
        details.insert(
            "map_center".into(),
            format!("({}, {}, {})", center[0], center[1], center[2]).into(),
        );
        for (key, linked, field) in [
            ("target", targets, "targets"),
            ("targetname", sources, "triggered_by"),
        ] {
            if let Some(&id) = entity.get(key).filter(|id| !id.is_empty()) {
                details.insert(key.into(), id.into());
                if !linked.is_empty() {
                    let names = linked.iter().map(|e| link_name(e)).collect();
                    details.insert(field.into(), Value::Array(names));
                }
            }
        }
        for (key, field) in [
            ("speed", "map_speed"),
            ("wait", "map_wait_seconds"),
            ("dmg", "map_damage"),
        ] {
            if let Some(n) = entity
                .get(key)
                .and_then(|s| s.parse::<f32>().ok())
                .filter(|n| n.is_finite())
            {
                details.insert(field.into(), n.into());
            }
        }
        result.brushes.insert(
            index,
            Brush {
                name: name(entity),
                bounds,
                center,
                details,
            },
        );
    }
    result.item_counts.retain(|_, count| *count != 0);
    Ok(result)
}

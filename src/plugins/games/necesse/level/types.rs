use super::super::decode::Decoder;
use anyhow::Result;
use serde_json::Value;

// LevelIdentifier.hashCode and PacketConnectRequest use Java String.hashCode
// over UTF-16 code units, with signed 32-bit wraparound.
pub(in super::super) fn java_hash(name: &str) -> i32 {
    name.encode_utf16()
        .fold(0i32, |hash, c| hash.wrapping_mul(31).wrapping_add(c as i32))
}

pub(in super::super) fn identifier(d: &mut Decoder<'_>) -> Result<()> {
    // LevelIdentifier can address an old island (including depth) or a
    // named level in the continuous world, e.g. "surface".
    let name = if d.flag("island")? {
        let x = d.i32("island_x")?;
        let y = d.i32("island_y")?;
        let depth = d.i32("dimension")?;
        let name = format!("{x}x{y}d{depth}");
        d.set("name", name.clone());
        name
    } else {
        d.string("name")?
    };
    d.set("hash", java_hash(&name));
    Ok(())
}

pub(in super::super) fn island(level: &Value) -> Option<[i32; 3]> {
    Some([
        level["island_x"].as_i64()? as i32,
        level["island_y"].as_i64()? as i32,
        level["dimension"].as_i64()? as i32,
    ])
}

// RegionManager uses 16 tiles per edge. A world pixel just west of zero is
// in region -1, so integer truncation toward zero would load the wrong map.
pub(in super::super) const TILES: i32 = 16;
pub(in super::super) const PIXELS: i32 = 32;

pub(in super::super) fn region_at(pos: &Value) -> Option<(i32, i32)> {
    let axis = |v: &Value| Some((v.as_f64()? / (TILES * PIXELS) as f64).floor() as i32);
    Some((axis(&pos["x"])?, axis(&pos["y"])?))
}

#[derive(Clone, Copy, Default)]
pub(in super::super) struct Bounds {
    pub hash: i32,
    pub size: [i32; 2],
}

impl Bounds {
    pub fn for_level(self, hash: i32) -> [i32; 2] {
        if self.hash == hash { self.size } else { [0, 0] }
    }
}

pub(super) fn addresses(d: &mut Decoder<'_>) -> Result<()> {
    let count = d.u16("count")?;
    d.list("regions", count.into(), |d, _| {
        d.i32("region_x")?;
        d.i32("region_y")?;
        Ok(())
    })
}

pub(super) fn regions(d: &mut Decoder<'_>, size: [i32; 2]) -> Result<()> {
    let n = d.u16("region_count")?;
    // A compact snapshot expands into many field ranges. Limit the amount
    // of metadata built by a single packet, independently of UDP framing.
    anyhow::ensure!(n <= 128, "Too many Necesse regions in one snapshot");
    d.list("regions", n.into(), |d, _| region(d, size))
}

fn edge(n: i32, r: i32) -> usize {
    if n == 0 {
        return TILES as usize;
    }
    if r < 0 {
        return 0;
    }
    (n - r.saturating_mul(TILES)).clamp(0, TILES) as usize
}

pub(super) fn region(d: &mut Decoder<'_>, size: [i32; 2]) -> Result<()> {
    let x = d.i32("region_x")?;
    let y = d.i32("region_y")?;
    let width = edge(size[0], x);
    let height = edge(size[1], y);
    let n = width * height;
    anyhow::ensure!(n > 0, "Necesse region outside map bounds");
    d.content("data", |d| {
        d.set("width", width);
        d.set("height", height);
        // RegionLayerRegistry: the biome and tile planes are row-major.
        for key in ["biome_ids", "tile_ids"] {
            d.values(key, n, |d, k| d.u16(k).map(|_| ()))?;
        }
        d.values("player_tiles", n, |d, k| d.flag(k).map(|_| ()))?;
        // ArrayObjectLayer emits the rotation and player-placed bit only for
        // occupied squares. A wall decoration can share a tile with the base.
        for (layer, name) in super::super::catalog::OBJECT_LAYER.iter().enumerate() {
            d.sparse(name, n, |d, i| {
                d.set("layer", layer);
                d.set(
                    "tile_x",
                    i64::from(x) * i64::from(TILES) + (i % width) as i64,
                );
                d.set(
                    "tile_y",
                    i64::from(y) * i64::from(TILES) + (i / width) as i64,
                );
                d.registry("block", super::super::catalog::OBJECT)?;
                d.u8("rotation")?;
                d.flag("player_placed")?;
                Ok(())
            })?;
        }
        // LogicRegionLayer visits columns before rows, unlike the preceding planes.
        d.sparse("gates", n, |d, i| {
            d.set(
                "tile_x",
                i64::from(x) * i64::from(TILES) + (i / height) as i64,
            );
            d.set(
                "tile_y",
                i64::from(y) * i64::from(TILES) + (i % height) as i64,
            );
            let id = d.registry("gate", super::super::catalog::LOGIC_GATE)?;
            gate(d, id)
        })?;
        d.values("wires", n, |d, k| d.u8(k).map(|_| ()))?;
        d.values("protected", n, |d, k| d.flag(k).map(|_| ()))?;
        d.flag("pirate_village")?;
        d.i32("settlement_uid")?;
        Ok(())
    })
}

// All gates start with four wire outputs. Each subclass then interleaves its
// input/output selectors by wire color. No length separates adjacent gates.
pub(in super::super) fn gate(d: &mut Decoder<'_>, id: u16) -> Result<()> {
    d.bits("outputs", 4)?;
    let fields: &[&str] = match id {
        0..=4 | 8..=10 => &["input", "output"],
        5 => &["input", "first", "second"],
        6 | 13 => &["activate", "reset", "output"],
        7 => &["increment", "decrement", "reset", "output"],
        11 | 14 => &["output"],
        12 => &[],
        _ => anyhow::bail!("Unknown Necesse gate type"),
    };
    if !fields.is_empty() {
        d.list("selectors", 4, |d, _| {
            for key in fields {
                d.flag(key)?;
            }
            Ok(())
        })?;
    }
    match id {
        5 => {
            d.flag("flipped")?;
        }
        6 => {
            d.flag("active")?;
        }
        7 => {
            d.u16("value")?;
            d.u16("maximum")?;
        }
        8 => {
            d.u16("period_ticks")?;
        }
        9 | 10 => {
            d.u16("delay_ticks")?;
            d.flag("active")?;
        }
        11 => {
            d.flag("players")?;
            d.flag("passive")?;
            d.flag("hostile")?;
            d.u8("range")?;
        }
        12 => {
            d.u8("sound")?;
            d.i8("semitone")?;
        }
        13 => {
            d.i32("duration")?;
            d.bits("directions", 4)?;
            d.flag("reverse")?;
            d.flag("active")?;
            d.i32("remaining")?;
        }
        14 => {
            d.bits("directions", 4)?;
            d.flag("active")?;
        }
        _ => {}
    }
    Ok(())
}

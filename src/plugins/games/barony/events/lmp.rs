//! Map files store editor records, not the live sprites used in ENTU.
use std::path::Path;

use super::catalog::read;

pub(super) struct Map {
    pub file: String,
    pub width: u32,
    pub height: u32,
    pub no_dig: bool,
    pub gap: u32,
    restricted_perimeter: bool,
    pub tiles: Vec<[u32; 3]>,
    pub records: Vec<Record>,
}

pub(super) struct Record {
    pub editor: u32,
    pub name: Option<String>,
    // Subroom records can sit outside their own footprint. Translate
    // these signed offsets into the parent before checking world bounds.
    pub x: i32,
    pub y: i32,
    // Only the first 11 words are needed for physical placements. Skip
    // longer tails (e.g. monster inventories) without indexing their data.
    pub attrs: [i32; 11],
}

impl Map {
    pub fn open(dir: &Path, name: &str) -> Option<Self> {
        // Only a single stem from the local manifest or generator is valid.
        // Never open a path supplied by a packet, even for custom levels.
        if name.is_empty()
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
        {
            return None;
        }
        let file = format!("{name}.lmp");
        let mut map = parse(&read(&dir.join(&file))?)?;
        if !map.restricted_perimeter && !name.starts_with("fortress") {
            map.gap = 1;
        }
        map.file = file;
        Some(map)
    }

    pub fn tile(&self, x: u32, y: u32) -> Option<&[u32; 3]> {
        // The on-disk array is column-major, three layers per cell.
        if x >= self.width || y >= self.height {
            return None;
        }
        self.tiles.get((x * self.height + y) as usize)
    }

    pub fn subroom(&self) -> Option<(u32, u32)> {
        // maps.cpp scans layers, rows and finally columns for the first
        // submap placeholder. That order differs from LMP serialization.
        for layer in 0..3 {
            for y in 0..self.height {
                for x in 0..self.width {
                    if self.tile(x, y)?[layer] == 201 {
                        return Some((x, y));
                    }
                }
            }
        }
        None
    }
}

fn word(bytes: &mut &[u8]) -> Option<u32> {
    let (value, rest) = bytes.split_first_chunk::<4>()?;
    *bytes = rest;
    Some(u32::from_le_bytes(*value))
}

// LMP uses little-endian 32-bit words. Pre-2.x levels such as warpzone
// have just a six-byte signature and no skybox, flags or entity properties.
pub(super) fn parse(bytes: &[u8]) -> Option<Map> {
    let (version, mut data) = if let Some(data) = bytes.strip_prefix(b"BARONY LMPV") {
        let (version, data) = data.split_first_chunk::<3>()?;
        let v = match version {
            [b'2', b'.', minor @ b'3'..=b'9'] => 20 + *minor - b'0',
            [b'3', b'.', minor @ b'0'..=b'2'] => 30 + *minor - b'0',
            _ => return None,
        };
        (v, data)
    } else {
        (1, bytes.strip_prefix(b"BARONY")?)
    };
    let hell = data.starts_with(b"Hell");
    data = data.get(64..)?; // Map name and author, 32 bytes each.
    let width = word(&mut data)?;
    let height = word(&mut data)?;
    let mut flags = [0; 16];
    if version != 1 {
        word(&mut data)?; // Skybox.
        for flag in &mut flags {
            *flag = word(&mut data)?;
        }
    }
    let area = width.checked_mul(height)? as usize;
    if area == 0 || area > data.len() / 12 {
        return None;
    }
    let mut tiles = Vec::with_capacity(area);
    for _ in 0..area {
        tiles.push([word(&mut data)?, word(&mut data)?, word(&mut data)?]);
    }
    let count = word(&mut data)? as usize;
    if count > data.len() / 12 {
        return None;
    }
    let mut records = Vec::with_capacity(count);
    for _ in 0..count {
        let editor = word(&mut data)?;
        let size = extra_words(editor, version) * 4;
        let mut attributes = data.get(..size)?;
        data = data.get(size..)?;
        // Monster data starts with sex and a fixed 128-byte name. Preserve
        // actual names only; the engine's scriptNPC placeholder is not one.
        // Editor books store a title key in thirteen little-endian words
        // after status, beatitude and identification. Never read book text.
        let name_bytes = match editor {
            162 => attributes.get(12..64),
            id if is_monster(id) => attributes.get(4..132),
            _ => None,
        };
        let name = name_bytes
            .and_then(|b| std::str::from_utf8(b.split(|&v| v == 0).next()?).ok())
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "scriptNPC" && !s.chars().any(char::is_control))
            .map(str::to_owned);
        let mut attrs = [0; 11];
        for attr in attrs.iter_mut().take(size / 4) {
            *attr = word(&mut attributes)? as i32;
        }
        // Keep even out-of-bounds markers in UID order. Skip their coordinates
        // only at placement time, as a discarded record shifts every later UID.
        records.push(Record {
            editor,
            name,
            x: word(&mut data)? as i32,
            y: word(&mut data)? as i32,
            attrs,
        });
    }
    // A changed record layout invalidates every predicted UID in this map.
    data.is_empty().then_some(Map {
        file: String::new(),
        width,
        height,
        no_dig: flags[6] >> 24 != 0,
        gap: flags[7] & 0xff,
        restricted_perimeter: hell,
        tiles,
        records,
    })
}

pub(super) fn is_monster(editor: u32) -> bool {
    matches!(editor,10
        | 27
        | 30
        | 35..=37
        | 48
        | 62
        | 70
        | 71
        | 75..=95
        | 163..=166
        | 188
        | 189
        | 193..=197
        | 204..=207
        | 246
        | 247)
}

// files.cpp::loadMap reads attributes before X/Y, with no length prefix.
// These are editor sprites, distinct from the world models in ENTU. Count
// every record, including invisible triggers: newEntity assigns one UID per record.
fn extra_words(sprite: u32, version: u8) -> usize {
    if version == 1 {
        return 0;
    }
    match sprite {
        1..=3 | 19 | 20 | 113 | 114 if version < 26 => 0,
        59 | 60 if version < 25 => 0,
        102..=105 if version < 24 => 0,
        127 if version < 25 => 3,
        // Monster stats, 128-byte name, 16 equipment slots and misc flags.
        id if is_monster(id) => 1 + 32 + 25 + 16 * 7 + 32,
        21 => 4 + usize::from(version >= 29), // Chest yaw is a double.
        8 => 6,
        97 => 6 + usize::from(version >= 29),
        106 | 116 | 120 | 130 => 5,
        1 | 19 | 20 | 60 | 113 | 114 | 115 | 121..=125 | 220 => 1,
        2 | 3 | 59 | 102..=105 | 118 => 3,
        119 => {
            if version >= 28 {
                4
            } else {
                1
            }
        } // Ceiling tile.
        127 => 57 + usize::from(version >= 32), // Floor decoration.
        131 => 7 + usize::from(version >= 30),  // Light RGB added in 3.0.
        132 => 60,
        133 => 5 + usize::from(version >= 29),
        161 => 14,
        162 => 16,
        169 | 178 | 212..=215 => 2,
        177 => {
            if version >= 27 {
                4
            } else {
                2
            }
        }
        179 => 11,
        185..=187 => 6,
        33 | 34 => usize::from(version >= 29),
        208..=211 => {
            if version >= 31 {
                6
            } else {
                3
            }
        }
        217 | 218 => 4,
        _ => 0,
    }
}

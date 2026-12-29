//! Optional local metadata for inline BSP models such as *23. A GoldSrc
//! snapshot contains their model index, not the map entity's classname.
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use binrw::BinRead;

#[derive(Clone, Debug)]
pub struct Brush {
    pub class: String,
    pub target_name: Option<String>,
    pub speed: Option<f32>,
}

#[derive(BinRead)]
#[br(little)]
struct Lump {
    offset: u32,
    size: u32,
}

#[derive(BinRead)]
#[br(little)]
struct Header {
    version: u32,
    lumps: [Lump; 15],
}

// Only the final map filename is taken from the server. Never resolve a
// game directory, nested path, Windows device name or drive from a packet.
fn filename(level: &str) -> Option<&str> {
    let name = level
        .strip_prefix("maps/")
        .or_else(|| level.strip_prefix("maps\\"))?;
    let stem = name.strip_suffix(".bsp")?;
    if stem.is_empty()
        || stem.len() > 128
        || stem.trim() != stem
        || !stem
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_ -[]()".contains(&b))
    {
        return None;
    }
    let lower = stem.to_ascii_lowercase();
    if matches!(lower.as_str(), "nul" | "aux" | "prn" | "con")
        || (lower.len() == 4
            && matches!(&lower[..3], "com" | "lpt")
            && lower.as_bytes()[3].is_ascii_digit())
    {
        return None;
    }
    Some(name)
}

pub fn load(level: &str, crc: u32) -> HashMap<u16, Brush> {
    let Some(name) = filename(level) else {
        return HashMap::new();
    };
    let mut roots = Vec::new();
    if let Some(dir) = std::env::var_os("TENTACLI_CS16_MAPS_DIR").filter(|p| !p.is_empty()) {
        roots.push(dir.into());
    } else {
        for base in [
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(Path::to_owned)),
            std::env::current_dir().ok(),
        ]
        .into_iter()
        .flatten()
        {
            roots.push(base.join("cstrike/maps"));
            roots.push(base.join("cstrike_downloads/maps"));
            roots.push(base.join("hlds/cstrike/maps"));
        }
        #[cfg(windows)]
        if let Some(programs) = std::env::var_os("ProgramFiles(x86)") {
            let install = PathBuf::from(programs).join("Steam/steamapps/common/Half-Life");
            roots.extend(installed_maps(&install));
        }
    }
    roots.dedup();
    roots
        .iter()
        .find_map(|dir| load_file(dir, name, crc))
        .unwrap_or_default()
}

fn open_map(dir: &Path, name: &str) -> Option<File> {
    let dir = dir.canonicalize().ok()?;
    let path = dir.join(name).canonicalize().ok()?;
    if path.parent()? != dir || !path.is_file() {
        return None;
    }
    File::open(path).ok()
}

fn load_file(dir: &Path, name: &str, crc: u32) -> Option<HashMap<u16, Brush>> {
    let mut file = open_map(dir, name)?;
    let length = file.metadata().ok()?.len();
    parse(&mut file, length, crc)
}

// Steam keeps maps obtained in-game in cstrike_downloads/maps alongside
// cstrike/maps (e.g. fy_snow). Only these known installation subfolders
// may supply the local file. Do not follow a link outside the game.
fn installed_maps(install: &Path) -> Vec<PathBuf> {
    let Ok(root) = install.canonicalize() else {
        return Vec::new();
    };
    ["cstrike", "cstrike_downloads"]
        .into_iter()
        .filter_map(|folder| {
            let expected = root.join(folder).join("maps");
            let dir = expected.canonicalize().ok()?;
            (dir == expected).then_some(dir)
        })
        .collect()
}

pub fn local_crc(game_dir: &Path, level: &str) -> Option<u32> {
    let name = filename(level)?;
    let mut file = installed_maps(game_dir.parent()?)
        .into_iter()
        .find_map(|dir| open_map(&dir, name))?;
    let length = file.metadata().ok()?.len();
    checksum(&mut file, length).map(|(_, crc)| crc)
}

// ReHLDS engine/crc.cpp CRC_MapFile processes lumps 1..14 in header
// order, without CRC32_Final. Lump 0 (entity text) is excluded, so these
// names describe the local map and may differ on modified servers.
fn checksum(file: &mut (impl Read + Seek), length: u64) -> Option<(Header, u32)> {
    let header = Header::read(file).ok()?;
    // Local work limits, not format limits. A missing, unsupported or
    // malformed BSP never prevents the observer from reading the stream.
    if header.version != 30
        || header.lumps[0].size > 4 * 1024 * 1024
        || header.lumps.iter().map(|l| u64::from(l.size)).sum::<u64>() > 128 * 1024 * 1024
        || header
            .lumps
            .iter()
            .any(|l| u64::from(l.offset) + u64::from(l.size) > length)
    {
        return None;
    }
    let mut hasher = crc32fast::Hasher::new();
    let mut chunk = [0; 16 * 1024];
    for lump in &header.lumps[1..] {
        file.seek(SeekFrom::Start(lump.offset.into())).ok()?;
        let mut remaining = lump.size as usize;
        while remaining != 0 {
            let count = remaining.min(chunk.len());
            file.read_exact(&mut chunk[..count]).ok()?;
            hasher.update(&chunk[..count]);
            remaining -= count;
        }
    }
    Some((header, !hasher.finalize()))
}

fn parse(file: &mut (impl Read + Seek), length: u64, crc: u32) -> Option<HashMap<u16, Brush>> {
    let (header, map_crc) = checksum(file, length)?;
    if map_crc != crc {
        return None;
    }
    let entities = &header.lumps[0];
    file.seek(SeekFrom::Start(entities.offset.into())).ok()?;
    let mut data = vec![0; entities.size as usize];
    file.read_exact(&mut data).ok()?;
    Some(brushes(&String::from_utf8_lossy(&data)))
}

// Map entity keys and values are quoted. Braces and // in a quoted
// value belong to that value, not to the surrounding entity definition.
fn token<'a>(input: &mut &'a str) -> Option<&'a str> {
    *input = input.trim_start();
    while input.starts_with("//") {
        *input = input.split_once('\n')?.1.trim_start();
    }
    match input.as_bytes().first()? {
        b'{' | b'}' => {
            let (value, rest) = input.split_at(1);
            *input = rest;
            Some(value)
        }
        b'"' => {
            let (value, rest) = input[1..].split_once('"')?;
            *input = rest;
            Some(value)
        }
        _ => None,
    }
}

fn brushes(mut text: &str) -> HashMap<u16, Brush> {
    let mut found = HashMap::new();
    let mut seen = HashSet::new();
    while token(&mut text) == Some("{") {
        let (mut model, mut class, mut target_name, mut speed) = (None, None, None, None);
        loop {
            let Some(key) = token(&mut text) else {
                return found;
            };
            if key == "}" {
                break;
            }
            let Some(value) = token(&mut text) else {
                return found;
            };
            match key {
                "model" => model = value.strip_prefix('*').and_then(|n| n.parse::<u16>().ok()),
                "classname"
                    if value.len() <= 64
                        && value
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'_') =>
                {
                    class = Some(value)
                }
                "targetname"
                    if !value.is_empty()
                        && value.len() <= 64
                        && !value.chars().any(char::is_control) =>
                {
                    target_name = Some(value)
                }
                "speed" => speed = value.parse::<f32>().ok().filter(|v| v.is_finite()),
                _ => {}
            }
        }
        let Some(index) = model.filter(|v| *v > 0) else {
            continue;
        };
        if !seen.insert(index) {
            found.remove(&index);
        } else if let Some(class) = class.filter(|s| !s.is_empty()) {
            found.insert(
                index,
                Brush {
                    class: class.to_owned(),
                    target_name: target_name.map(str::to_owned),
                    speed,
                },
            );
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[cfg(feature = "recording")]
    #[test]
    fn cs16_custom_map_uses_installed_downloads_and_checks_the_file() -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        let game = root.path().join("cstrike");
        let downloads = root.path().join("cstrike_downloads/maps");
        std::fs::create_dir_all(game.join("maps"))?;
        std::fs::create_dir_all(&downloads)?;
        // A v30 header with only the plane lump populated.
        let mut bytes = vec![0u8; 124];
        bytes[..4].copy_from_slice(&30u32.to_le_bytes());
        bytes[12..16].copy_from_slice(&124u32.to_le_bytes());
        bytes[16..20].copy_from_slice(&3u32.to_le_bytes());
        bytes.extend(b"xyz");
        std::fs::write(downloads.join("fy_snow.bsp"), bytes)?;
        assert_eq!(
            local_crc(&game, "maps/fy_snow.bsp"),
            Some(!crc32fast::hash(b"xyz"))
        );
        assert_eq!(local_crc(&game, "maps/../fy_snow.bsp"), None);
        assert_eq!(local_crc(&game, "maps/missing.bsp"), None);
        Ok(())
    }

    #[test]
    fn only_a_local_matching_map_can_supply_vehicle_metadata() {
        // Header, text lump, then two other lumps stored in reverse order.
        // The server CRC follows lump numbers, not physical file order.
        let text = br#"{
            "classname" "func_vehicle"
            "model" "*23"
            "targetname" "truck"
            "speed" "240"
        }"#;
        let start = 4 + 15 * 8;
        let data = start + text.len() as u32;
        let mut bytes = 30u32.to_le_bytes().to_vec();
        for value in [start, text.len() as u32, data + 4, 3, data, 4] {
            bytes.extend(value.to_le_bytes());
        }
        bytes.resize(start as usize, 0);
        bytes.extend(text);
        bytes.extend(b"4567123");
        let length = bytes.len() as u64;
        let crc = !crc32fast::hash(b"1234567");
        let mut file = Cursor::new(bytes);
        let brushes = parse(&mut file, length, crc).unwrap();
        assert_eq!(brushes[&23].class, "func_vehicle");
        assert_eq!(brushes[&23].target_name.as_deref(), Some("truck"));
        assert_eq!(brushes[&23].speed, Some(240.0));
        file.set_position(0);
        assert!(parse(&mut file, length, crc ^ 1).is_none());
        file.set_position(0);
        assert!(parse(&mut file, length - 1, crc).is_none());
    }

    #[test]
    fn ambiguous_inline_models_and_unsafe_paths_are_ignored() {
        let found = brushes(
            r#"
            // A brush shared by different map entities is ambiguous.
            {"classname" "func_door" "model" "*1"}
            {"classname" "func_vehicle" "model" "*1"}
            {"classname" "func_train" "model" "*2" "message" "// { }"}
        "#,
        );
        assert!(!found.contains_key(&1));
        assert_eq!(found[&2].class, "func_train");
        assert_eq!(filename("maps/de_survivor.bsp"), Some("de_survivor.bsp"));
        for path in [
            "maps/../foo.bsp",
            "maps/..\\foo.bsp",
            "C:\\a.bsp",
            "maps/CON.bsp",
            "maps/com1.bsp",
            "maps/x:y.bsp",
            "maps/AUX .bsp",
            "maps/a.txt",
            "maps/.bsp",
        ] {
            assert_eq!(filename(path), None, "{path}");
        }
    }
}

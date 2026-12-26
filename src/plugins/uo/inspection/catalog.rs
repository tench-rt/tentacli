use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use super::cliloc::Cliloc;

#[derive(Default)]
pub(in crate::plugins::uo) struct Catalog {
    tiles: HashMap<u16, String>,
    hues: HashMap<u16, String>,
    pub(super) sounds: HashMap<u16, String>,
    types: HashMap<u16, &'static str>,
    pub(super) cliloc: Cliloc,
}

impl Catalog {
    pub fn installed(version: [u8; 4]) -> Self {
        dirs_next::home_dir()
            .map(|dir| Self::load(&dir.join("UO/Ultima Online Classic"), version))
            .unwrap_or_default()
    }

    pub(super) fn load(dir: &Path, version: [u8; 4]) -> Self {
        let mut data = Self::default();
        let Ok(entries) = dir.read_dir() else {
            return data;
        };
        let mut sounds = super::sounds::Archives::default();
        for file in entries.flatten() {
            let name = file.file_name().to_string_lossy().to_ascii_lowercase();
            match name.as_str() {
                "soundlegacymul.uop" => sounds.uop = Some(file.path()),
                "soundidx.mul" => sounds.index = Some(file.path()),
                "sound.mul" => sounds.mul = Some(file.path()),
                "sound.def" => sounds.aliases = Some(file.path()),
                "tiledata.mul" => {
                    if let Some(bytes) = read(&file.path(), 4 << 20) {
                        data.read_tiles(&bytes, version >= [7, 0, 9, 0]);
                    }
                }
                "hues.mul" => {
                    if let Some(bytes) = read(&file.path(), 4 << 20) {
                        data.read_hues(&bytes);
                    }
                }
                "mobtypes.txt" => {
                    if let Some(bytes) = read(&file.path(), 1 << 20) {
                        data.read_types(&String::from_utf8_lossy(&bytes));
                    }
                }
                "cliloc.enu" => {
                    if let Some(entries) =
                        read(&file.path(), 16 << 20).and_then(|b| Cliloc::read(&b))
                    {
                        data.cliloc = entries;
                    }
                }
                _ => {}
            }
        }
        data.sounds = sounds.load();
        data
    }

    fn read_hues(&mut self, bytes: &[u8]) {
        // Each group has a four-byte header followed by eight palette entries.
        // On the wire palette IDs start at 1. Zero preserves the original art.
        let entries = bytes
            .chunks_exact(708)
            .flat_map(|group| group[4..].chunks_exact(88));
        for (index, entry) in entries.take(0x7fff).enumerate() {
            let bytes = entry[68..].split(|b| *b == 0).next().unwrap_or_default();
            if let Ok(name) = std::str::from_utf8(bytes)
                && !name.trim().is_empty()
                && !name.chars().any(char::is_control)
            {
                self.hues.insert(index as u16 + 1, name.trim().to_owned());
            }
        }
    }

    pub fn hue(&self, raw: u16) -> String {
        if raw == 0 {
            return "Default (no tint)".into();
        }
        let id = raw & 0x7fff;
        let name = match self.hues.get(&id).map(String::as_str) {
            Some(name) if name.starts_with("SkinHue") => "Skin tone",
            Some(name) if name.starts_with("HairHue") => "Hair color",
            Some(name) if !name.starts_with("Hue (") => name,
            _ => "Tint",
        };
        let mode = if raw & 0x8000 != 0 {
            ", partial tint"
        } else {
            ""
        };
        format!("{name} (palette {id}{mode})")
    }

    fn read_types(&mut self, text: &str) {
        for line in text.lines() {
            let mut fields = line.split_whitespace();
            let Some(id) = fields.next().and_then(|n| n.parse().ok()) else {
                continue;
            };
            let kind = match fields.next() {
                Some("HUMAN") => "Human",
                Some("ANIMAL") => "Animal",
                Some("MONSTER") => "Monster",
                Some("SEA_MONSTER") => "SeaMonster",
                Some("EQUIPMENT") => "Equipment",
                _ => continue,
            };
            self.types.insert(id, kind);
        }
    }

    fn read_tiles(&mut self, bytes: &[u8], modern: bool) {
        // 512 land groups precede the statics. Both have a 4-byte header per 32 tiles.
        let (land, item) = if modern { (30, 41) } else { (26, 37) };
        let Some(statics) = bytes.get(512 * (4 + 32 * land)..) else {
            return;
        };
        let groups = statics.chunks_exact(4 + 32 * item);
        if !groups.remainder().is_empty() {
            return;
        }
        for (index, record) in groups
            .flat_map(|g| g[4..].chunks_exact(item))
            .take(65536)
            .enumerate()
        {
            let raw = &record[item - 20..];
            let name = raw.split(|&v| v == 0).next().unwrap_or_default();
            if let Ok(name) = std::str::from_utf8(name)
                && !name.trim().is_empty()
                && !name.chars().any(char::is_control)
            {
                self.tiles.insert(index as u16, name.trim().to_owned());
            }
        }
    }

    pub fn item(&self, graphic: u16) -> Option<&str> {
        self.tiles.get(&graphic).map(String::as_str).or_else(|| {
            Some(match graphic {
                0x0E75 => "backpack",
                0x0E76 => "bag",
                0x0EED => "gold coin",
                0x0F5E => "broadsword",
                0x2006 => "corpse",
                0x3728 => "smoke",
                _ => return None,
            })
        })
    }

    pub fn kind(&self, body: u16) -> Option<&'static str> {
        self.types.get(&body).copied().or(match body {
            400..=403 | 605..=608 | 666 | 667 | 694 | 695 => Some("Human"),
            5 | 6 | 200..=221 | 223 | 225 | 226 | 228 | 231..=234 | 237 | 238 | 290..=292 => {
                Some("Animal")
            }
            1..=4 | 7..=16 | 17 | 18 | 24 | 39 | 50 | 53..=57 => Some("Monster"),
            _ => None,
        })
    }
}

pub(super) fn read(path: &Path, max: u64) -> Option<Vec<u8>> {
    if !path.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(max + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= max).then_some(bytes)
}

// Body IDs describe artwork. They do not identify a character or its profession.
pub(super) fn body_name(body: u16) -> Option<&'static str> {
    Some(match body {
        1 => "Ogre",
        2 | 18 => "Ettin",
        3 => "Rotting Corpse",
        4 => "Gargoyle",
        5 => "Eagle",
        6 => "Bird",
        7 => "Orc Captain",
        8 => "Corpser",
        9 | 10 => "Daemon",
        12 | 59 => "Dragon",
        13 => "Air Elemental",
        14 => "Earth Elemental",
        15 => "Fire Elemental",
        16 => "Water Elemental",
        17 | 41 => "Orc",
        20 => "Frost Spider",
        21 => "Giant Serpent",
        22 => "Gazer",
        23 => "Dire Wolf",
        24 => "Lich",
        25 | 27 => "Gray Wolf",
        28 => "Giant Spider",
        29 => "Gorilla",
        30 => "Harpy",
        33 | 35 | 36 => "Lizardman",
        39 => "Mongbat",
        42 | 44 | 45 => "Ratman",
        47 => "Reaper",
        48 => "Scorpion",
        50 | 56 | 57 => "Skeleton",
        51 => "Slime",
        53..=55 => "Troll",
        58 => "Wisp",
        63 => "Cougar",
        74 => "Imp",
        75 => "Cyclops",
        76 => "Titan",
        77 => "Kraken",
        80 => "Giant Frog",
        81 => "Bullfrog",
        88 => "Mountain Goat",
        101 => "Centaur",
        116 | 177..=179 => "Nightmare",
        122 | 192 => "Unicorn",
        128 => "Pixie",
        154 => "Mummy",
        155 => "Zombie",
        169 => "Fire Beetle",
        187 | 188 => "Ridgeback",
        189 => "Orc Lord",
        190 => "Fire Steed",
        191 => "Kirin",
        194 => "Swamp Dragon",
        195 => "Giant Beetle",
        200 | 204 | 226 | 228 => "Horse",
        201 => "Cat",
        202 | 206 => "Lizard",
        203 => "Pig",
        205 => "Rabbit",
        207 | 223 => "Sheep",
        208 => "Chicken",
        209 => "Goat",
        210 => "Desert Ostard",
        211 => "Black Bear",
        212 => "Grizzly Bear",
        213 => "Polar Bear",
        214 => "Panther",
        215 | 238 => "Rat",
        216 | 231 => "Cow",
        217 => "Dog",
        218 => "Forest Ostard",
        219 => "Frenzied Ostard",
        220 => "Llama",
        221 => "Walrus",
        225 => "Timber Wolf",
        232 | 233 => "Bull",
        234 => "Great Hart",
        237 => "Hind",
        243 => "Hiryu",
        246 => "Bake Kitsune",
        277 => "Cu Sidhe",
        290 => "Boar",
        291 => "Pack Horse",
        292 => "Pack Llama",
        400 => "Human Male",
        401 => "Human Female",
        402 => "Human Male Ghost",
        403 => "Human Female Ghost",
        605 => "Elf Male",
        606 => "Elf Female",
        607 => "Elf Male Ghost",
        608 => "Elf Female Ghost",
        666 => "Gargoyle Male",
        667 => "Gargoyle Female",
        694 => "Gargoyle Male Ghost",
        695 => "Gargoyle Female Ghost",
        _ => return None,
    })
}

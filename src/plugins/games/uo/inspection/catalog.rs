use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

use futures::FutureExt;
use futures::future::{BoxFuture, Shared};

use super::cliloc::Cliloc;
use crate::client::{CtxMap, Packet};
use crate::plugins::games::uo::opcodes::Opcode;

type Background<T> = Shared<BoxFuture<'static, Arc<T>>>;

fn background<T: Default + Send + Sync + 'static>(
    load: impl FnOnce() -> T + Send + 'static,
) -> Background<T> {
    tokio::task::spawn_blocking(load)
        .map(|result| Arc::new(result.unwrap_or_default()))
        .boxed()
        .shared()
}

// The same client files serve the login relay and any reconnects. A worker
// never holds a session lock or writes back into a previous game session.
#[derive(Clone)]
pub struct CatalogLoad {
    version: [u8; 4],
    labels: Background<Catalog>,
}

impl CatalogLoad {
    pub fn start(ctx: &mut CtxMap, version: [u8; 4]) -> &Self {
        if ctx
            .get::<Self>()
            .is_some_and(|load| load.version != version)
        {
            ctx.remove::<Self>();
        }
        ctx.entry::<Self>().or_insert_with(|| Self {
            version,
            labels: background(move || Catalog::installed(version, true)),
        })
    }

    pub(super) fn get(&self) -> Option<&Arc<Catalog>> {
        self.labels.peek()
    }

    pub(super) fn pending(&self, packet: &Packet, opcode: u8) -> Option<BoxFuture<'static, ()>> {
        let labels = self.get();
        if labels.is_some_and(|c| c.translations.as_ref().is_none_or(|t| t.peek().is_some())) {
            return None;
        }

        // Only packets with Cliloc references need the large translation table.
        // Modern character lists can include localized city descriptions.
        let offsets = &packet.metadata.offsets_info;
        let localized = match opcode {
            Opcode::CLIENT_VERSION | Opcode::PING | Opcode::PROPERTY_LIST_INFO => return None,
            Opcode::CHARACTER_LIST if !offsets.keys().any(|k| k.ends_with("/description")) => {
                return None;
            }
            Opcode::CHARACTER_LIST
            | Opcode::LOCALIZED_MESSAGE
            | Opcode::LOCALIZED_AFFIX
            | Opcode::OBJECT_PROPERTIES
            | Opcode::BUFF => true,
            Opcode::EXTENDED_COMMAND => offsets.keys().any(|k| k.ends_with("/localized_text_id")),
            _ => false,
        };
        if offsets.is_empty() || (labels.is_some() && !localized) {
            return None;
        }
        let labels = self.labels.clone();
        Some(
            async move {
                let catalog = labels.await;
                if localized && let Some(text) = &catalog.translations {
                    text.clone().await;
                }
            }
            .boxed(),
        )
    }
}

#[derive(Default)]
pub struct Catalog {
    tiles: Tiles,
    hues: HashMap<u16, String>,
    pub(super) sounds: HashMap<u16, String>,
    types: HashMap<u16, &'static str>,
    cliloc: Cliloc,
    translations: Option<Background<Cliloc>>,
}

impl Catalog {
    pub fn installed(version: [u8; 4], preload: bool) -> Self {
        dirs_next::home_dir()
            .map(|dir| Self::read_dir(&dir.join("UO/Ultima Online Classic"), version, preload))
            .unwrap_or_default()
    }

    #[cfg(test)]
    pub(super) fn load(dir: &Path, version: [u8; 4]) -> Self {
        Self::read_dir(dir, version, false)
    }

    fn read_dir(dir: &Path, version: [u8; 4], preload: bool) -> Self {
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
                        data.tiles = Tiles::new(bytes, version >= [7, 0, 9, 0]);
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
                    let load = move || {
                        let cache = dirs_next::cache_dir()
                            .map(|dir| dir.join("tentacli/uo/cliloc-enu.cache"));
                        read(&file.path(), 16 << 20)
                            .and_then(|b| Cliloc::read(&b, cache.as_deref()))
                            .unwrap_or_default()
                    };
                    if preload {
                        data.translations = Some(background(load));
                    } else {
                        data.cliloc = load();
                    }
                }
                _ => {}
            }
        }
        data.sounds = sounds.load();
        data
    }

    pub(super) fn cliloc(&self) -> &Cliloc {
        self.translations
            .as_ref()
            .and_then(Shared::peek)
            .map(Arc::as_ref)
            .unwrap_or(&self.cliloc)
    }

    fn read_hues(&mut self, bytes: &[u8]) {
        // Each group has a four-byte header followed by eight palette entries.
        // On the wire palette IDs start at 1. Zero preserves the original art.
        let (groups, _) = bytes.as_chunks::<708>();
        let entries = groups
            .iter()
            .flat_map(|group| group[4..].as_chunks::<88>().0);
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

    pub fn item(&self, graphic: u16) -> Option<&str> {
        self.tiles.name(graphic).or_else(|| {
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

// Graphic IDs index fixed-size records. Keep the table and decode only
// requested names instead of allocating up to 65,536 strings at login.
#[derive(Default)]
struct Tiles {
    bytes: Vec<u8>,
    start: usize,
    size: usize,
}

impl Tiles {
    fn new(bytes: Vec<u8>, modern: bool) -> Self {
        // 512 land groups precede the statics. Both have a 4-byte header per 32 tiles.
        let (land, size) = if modern { (30, 41) } else { (26, 37) };
        let start = 512 * (4 + 32 * land);
        if bytes.len() < start || !(bytes.len() - start).is_multiple_of(4 + 32 * size) {
            return Self::default();
        }
        Self { bytes, start, size }
    }

    fn name(&self, graphic: u16) -> Option<&str> {
        let index = usize::from(graphic);
        let end = self.start + (index / 32 + 1) * 4 + (index + 1) * self.size;
        // The last 20 bytes hold a NUL-padded label in both layouts.
        let record = self.bytes.get(..end)?;
        let name = record[end - 20..].split(|&v| v == 0).next()?;
        let name = std::str::from_utf8(name).ok()?;
        (!name.trim().is_empty() && !name.chars().any(char::is_control)).then(|| name.trim())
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::MetadataValue;
    use crate::plugins::games::uo::inspection::Inspector;
    use crate::plugins::games::uo::{config::Config, network, protocol};
    use tokio::sync::{RwLock, oneshot};

    #[test]
    fn tile_names_span_groups_in_both_client_layouts() {
        for (modern, land, size) in [(true, 30, 41), (false, 26, 37)] {
            let group = 4 + 32 * size;
            let mut bytes = vec![0; 512 * (4 + 32 * land) + 2 * group];
            let end = bytes.len() - group;
            bytes[end - 20..end - 17].copy_from_slice(b"one");
            let next = end + 4 + size - 20;
            bytes[next..next + 3].copy_from_slice(b"two");
            let tiles = Tiles::new(bytes, modern);
            assert_eq!(tiles.name(31), Some("one"));
            assert_eq!(tiles.name(32), Some("two"));
            assert_eq!(tiles.name(64), None);
            let mut truncated = tiles.bytes;
            truncated.pop();
            assert_eq!(Tiles::new(truncated, modern).name(31), None);
        }
    }

    #[tokio::test]
    async fn early_packets_do_not_wait_for_translations_or_lose_the_first_label() {
        let config: Config = toml::from_str(include_str!("../connection.toml")).unwrap();
        let (send, receive) = oneshot::channel();
        let catalog = Catalog {
            translations: Some(async move { receive.await.unwrap() }.boxed().shared()),
            ..Default::default()
        };
        let load = CatalogLoad {
            version: config.game.version,
            labels: futures::future::ready(Arc::new(catalog)).boxed().shared(),
        };
        let mut ctx = CtxMap::default();
        ctx.insert(load.clone());
        assert!(
            CatalogLoad::start(&mut ctx, config.game.version)
                .labels
                .ptr_eq(&load.labels)
        );
        ctx.insert(Inspector::loading(load.clone()));
        let context = RwLock::new(ctx);
        let mut list = Packet::default();
        list.metadata
            .offsets_info
            .insert("slot_count".into(), MetadataValue { offset: 0, size: 1 });
        assert!(load.pending(&list, Opcode::CHARACTER_LIST).is_none());
        list.metadata.offsets_info.insert(
            "cities/0/description".into(),
            MetadataValue { offset: 1, size: 4 },
        );
        assert!(load.pending(&list, Opcode::CHARACTER_LIST).is_some());

        let mut mobile = network::read_packet(
            &[0x77, 0, 0, 0, 1, 0, 217, 6, 62, 6, 59, 20, 0, 9, 1, 0, 3],
            Default::default(),
            &config,
        )
        .unwrap();
        protocol::inspect_incoming(&mut mobile, &config).unwrap();
        Inspector::annotate_incoming(&context, &mut mobile, &config)
            .now_or_never()
            .unwrap()
            .unwrap();
        assert!(mobile.content.json.contains("Dog"));

        let mut properties = network::read_packet(
            &[
                0xD6, 0, 25, 0, 1, 0x40, 0, 0, 1, 0, 0, 0, 0, 0, 3, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0,
            ],
            Default::default(),
            &config,
        )
        .unwrap();
        protocol::inspect_incoming(&mut properties, &config).unwrap();
        {
            let task = Inspector::annotate_incoming(&context, &mut properties, &config);
            tokio::pin!(task);
            assert!(futures::poll!(&mut task).is_pending());
            assert!(context.try_write().is_ok());
            let text = Cliloc::read(b"\0\0\0\0\0\0\x01\0\0\0\0\x05\0apple", None).unwrap();
            assert!(send.send(Arc::new(text)).is_ok());
            task.await.unwrap();
        }
        assert!(properties.content.json.contains("apple"));
    }
}

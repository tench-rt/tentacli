//! Optional WotLK 3.3.5a client data. Only the localized names survive loading.
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Once};

use crate::client::ConfigParser;
use crate::plugins::games::wow::wotlk::config::Config;

pub(super) static CATALOG: LazyLock<Catalog> = LazyLock::new(Catalog::installed);

// Start reading before the first world packet. Reconnects and replays in the
// same process use the same tables. Synchronous decoders can use CATALOG too.
pub(super) fn preload() {
    static START: Once = Once::new();
    if let Ok(runtime) = tokio::runtime::Handle::try_current() {
        START.call_once(|| {
            runtime.spawn_blocking(|| LazyLock::force(&CATALOG));
        });
    }
}

type Names = HashMap<u32, Box<str>>;

#[derive(Default)]
pub(super) struct Catalog {
    pub spells: Names,
    pub achievements: Names,
    pub enchantments: Names,
    pub maps: Names,
    pub zones: Names,
}

impl Catalog {
    fn installed() -> Self {
        let dir = std::env::var_os("TENTACLI_WOW_DBC_DIR")
            .map(PathBuf::from)
            .or_else(|| {
                let local = PathBuf::from("dbc");
                local.is_dir().then_some(local)
            })
            .or_else(|| dirs_next::home_dir().map(|p| p.join("cmangos/run/bin/dbc")));
        let Some(dir) = dir.filter(|p| p.is_dir()) else {
            return Self::default();
        };
        let locale = ConfigParser::parse_from_file::<Config, _>("wow/wotlk/connection.toml")
            .ok()
            .and_then(|cfg| cfg.game)
            .map(|game| locale_slot(&game.locale))
            .unwrap_or(0);
        Self::load(&dir, locale)
    }

    fn load(dir: &Path, locale: usize) -> Self {
        // Build 12340 field counts and the first of 16 localized name offsets.
        // Item.dbc has display IDs but no item names. Those come from the server.
        Self {
            spells: read(&dir.join("Spell.dbc"), 234, 136, locale).unwrap_or_default(),
            achievements: read(&dir.join("Achievement.dbc"), 62, 4, locale).unwrap_or_default(),
            enchantments: read(&dir.join("SpellItemEnchantment.dbc"), 38, 14, locale)
                .unwrap_or_default(),
            maps: read(&dir.join("Map.dbc"), 66, 5, locale).unwrap_or_default(),
            zones: read(&dir.join("AreaTable.dbc"), 36, 11, locale).unwrap_or_default(),
        }
    }
}

fn locale_slot(locale: &str) -> usize {
    match locale {
        "koKR" => 1,
        "frFR" => 2,
        "deDE" => 3,
        "zhCN" => 4,
        "zhTW" => 5,
        "esES" => 6,
        "esMX" => 7,
        "ruRU" => 8,
        _ => 0,
    }
}

fn word(bytes: &[u8], index: usize) -> u32 {
    u32::from_le_bytes(bytes[index * 4..][..4].try_into().unwrap())
}

fn read(path: &Path, columns: usize, first: usize, locale: usize) -> Option<Names> {
    let mut file = File::open(path).ok()?;
    let mut header = [0; 20];
    file.read_exact(&mut header).ok()?;
    let count = word(&header, 1) as usize;
    let stride = columns * 4;
    let size = word(&header, 4) as usize;
    // Local file limits, independent of the wire protocol. Read fixed-size
    // records one at a time instead of retaining the entire Spell.dbc.
    if &header[..4] != b"WDBC"
        || word(&header, 2) as usize != columns
        || word(&header, 3) as usize != stride
        || count > 200_000
        || size > 32 << 20
    {
        return None;
    }
    let strings_at = header.len() + count * stride;
    if file.metadata().ok()?.len() != (strings_at + size) as u64 {
        return None;
    }
    file.seek(SeekFrom::Start(strings_at as u64)).ok()?;
    let mut strings = vec![0; size];
    file.read_exact(&mut strings).ok()?;
    file.seek(SeekFrom::Start(header.len() as u64)).ok()?;
    let mut records = BufReader::new(file);
    let mut row = vec![0; stride];
    let mut names = Names::with_capacity(count);
    for _ in 0..count {
        records.read_exact(&mut row).ok()?;
        let id = word(&row, 0);
        // Single-locale extractions can populate only one non-English slot.
        let name = [locale, 0].into_iter().chain(1..16).find_map(|slot| {
            let offset = word(&row, first + slot) as usize;
            if offset == 0 {
                return None;
            }
            let tail = strings.get(offset..)?;
            // Bound scans and label allocations even for a broken string block.
            let end = tail.iter().take(513).position(|&b| b == 0)?;
            let value = std::str::from_utf8(&tail[..end]).ok()?.trim();
            (!value.is_empty() && !value.chars().any(char::is_control)).then_some(value)
        });
        if let Some(name) = name {
            names.insert(id, name.into());
        }
    }
    Some(names)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn activity_catalog_handles_locale_fallback_and_invalid_tables() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("Spell.dbc");
        let strings = "\0Throw\0Бросок\0".as_bytes();
        let mut bytes = b"WDBC".to_vec();
        for n in [2u32, 234, 936, strings.len() as u32] {
            bytes.extend(n.to_le_bytes());
        }
        let mut row = [0u32; 234];
        row[0] = 2764;
        row[136] = 1;
        row[136 + 8] = 7;
        bytes.extend(row.into_iter().flat_map(u32::to_le_bytes));
        row[0] = 27;
        row[136] = u32::MAX;
        bytes.extend(row.into_iter().flat_map(u32::to_le_bytes));
        bytes.extend(strings);
        fs::write(&file, &bytes).unwrap();
        let ru = Catalog::load(temp.path(), locale_slot("ruRU"));
        assert_eq!(&*ru.spells[&2764], "Бросок");
        let de = Catalog::load(temp.path(), locale_slot("deDE"));
        assert_eq!(&*de.spells[&2764], "Throw");
        assert_eq!(&*de.spells[&27], "Бросок");
        assert!(!de.spells.contains_key(&42));
        assert!(de.enchantments.is_empty());
        fs::write(&file, &bytes[..bytes.len() - 1]).unwrap();
        assert!(Catalog::load(temp.path(), 0).spells.is_empty());
        bytes[8..12].copy_from_slice(&232u32.to_le_bytes());
        fs::write(&file, bytes).unwrap();
        assert!(Catalog::load(temp.path(), 0).spells.is_empty());
    }
}

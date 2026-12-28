//! Optional names and level layouts from the local Barony installation.
//! No game files are bundled or sent to the host.
use serde::Deserialize;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use super::breakables::Breakables;
use super::maps::Maps;

pub(super) static LOCAL: LazyLock<Catalog> = LazyLock::new(|| {
    installation()
        .map(|root| Catalog::load(&root))
        .unwrap_or_default()
});

fn installation() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("BARONY_DATA_DIR") {
        return (!dir.is_empty()).then(|| PathBuf::from(dir));
    }
    let steam = Path::new("steamapps/common/Barony");
    [
        ("ProgramFiles(x86)", "Steam"),
        ("ProgramFiles", "Steam"),
        ("HOME", ".local/share/Steam"),
        ("HOME", ".steam/steam"),
        ("HOME", "Library/Application Support/Steam"),
    ]
    .into_iter()
    .filter_map(|(base, dir)| Some(PathBuf::from(std::env::var_os(base)?).join(dir).join(steam)))
    .find(|path| path.is_dir())
}

// Themes replace selected models and descriptions without changing their
// protocol IDs. Use local asset loading evidence, not the replay date:
// Barony can force a theme or disable the holiday entirely.
fn theme(log: &str) -> Option<&'static str> {
    log.lines()
        .rev()
        .filter_map(|line| {
            let (_, file) = line.split_once("] loading image '")?;
            ["merry", "scarony"].into_iter().find(|name| {
                file.starts_with(&format!(".//themes/{name}/"))
                    || file.starts_with(&format!("./themes/{name}/"))
            })
        })
        .next()
}

// A local limit per index or LMP file, independent of packet size.
pub(super) fn read(path: &Path) -> Option<Vec<u8>> {
    const LIMIT: u64 = 8 * 1024 * 1024;
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = vec![];
    file.take(LIMIT + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() <= LIMIT as usize).then_some(bytes)
}

#[derive(Default)]
pub(super) struct Catalog {
    pub root: Option<PathBuf>,
    models: Vec<String>,
    npc_names: HashMap<String, String>,
    sprites: Vec<String>,
    items: HashMap<u64, String>,
    variants: HashMap<u64, Vec<u64>>,
    pub maps: Maps,
    pub breakables: Breakables,
    pub theme: Option<&'static str>,
}

#[derive(Deserialize)]
struct Index<T> {
    items: HashMap<String, T>,
}

#[derive(Deserialize)]
struct Item {
    item_id: u16,
    third_person_model_index: u16,
    item_images: Vec<serde::de::IgnoredAny>,
}

#[derive(Deserialize)]
struct Names {
    name_identified: String,
}

impl Catalog {
    fn load(root: &Path) -> Self {
        let mut data = Self {
            root: Some(root.to_owned()),
            maps: Maps::load(&root.join("maps")),
            breakables: Breakables::load(root),
            theme: read(&root.join("log.txt"))
                .and_then(|bytes| theme(&String::from_utf8_lossy(&bytes))),
            ..Default::default()
        };
        if let Some(index) = read(&root.join("data/monster_data.json"))
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            && let Some(monsters) = index["monsters"].as_object()
        {
            for monster in monsters.values() {
                if let Some(special) = monster["specialNPCs"].as_object() {
                    for (key, npc) in special {
                        if let Some(name) = npc["localized_name"].as_str().filter(|s| !s.is_empty())
                        {
                            data.npc_names.insert(key.to_owned(), name.to_owned());
                        }
                    }
                }
            }
        }
        // Zero-based sprite indices include blank lines. ENTU's SPRITE
        // flag selects the 2D image table instead of the voxel model table.
        for (file, rows) in [
            ("models/models.txt", &mut data.models),
            ("images/sprites.txt", &mut data.sprites),
        ] {
            if let Some(bytes) = read(&root.join(file)) {
                *rows = String::from_utf8_lossy(&bytes)
                    .lines()
                    .map(|s| s.trim().replace('\\', "/"))
                    .collect();
            }
        }
        if let Some(bytes) = read(&root.join("items/items.json"))
            && let Ok(items) = serde_json::from_slice::<Index<Item>>(&bytes)
        {
            let mut names = read(&root.join("lang/item_names.json"))
                .and_then(|b| serde_json::from_slice::<Index<Names>>(&b).ok())
                .map(|n| n.items)
                .unwrap_or_default();
            if let Some(theme) = data.theme
                && let Some(bytes) =
                    read(&root.join("themes").join(theme).join("lang/item_names.json"))
                && let Ok(overrides) = serde_json::from_slice::<Index<Names>>(&bytes)
            {
                names.extend(overrides.items);
            }
            data.index(items.items, names);
        }
        data
    }

    fn index(&mut self, items: HashMap<String, Item>, names: HashMap<String, Names>) {
        for (key, entry) in items {
            let id = u64::from(entry.item_id);
            let name = names
                .get(&key)
                .map(|n| n.name_identified.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| key.replace('_', " "));
            self.items.insert(id, name);
            // items.cpp::itemModel uses the third-person model plus the
            // appearance modulo the number of images. Spell icons are not
            // ground items. Four player colors share one duck model.
            let base = u64::from(entry.third_person_model_index);
            if base == 0 || key == "spell_item" {
                continue;
            }
            let mut add = |offset| self.variants.entry(base + offset).or_default().push(id);
            if key == "magicstaff_scepter" {
                // A depleted scepter skips the first-person model at +1.
                add(0);
                add(2);
            } else {
                let count = match key.as_str() {
                    "tool_duck" => entry.item_images.len().div_ceil(4),
                    _ => entry.item_images.len(),
                };
                for offset in 0..count as u64 {
                    add(offset);
                }
            }
        }
    }

    pub fn themed_name(&self, sprite: u64) -> Option<&'static str> {
        Some(match (self.theme?, sprite) {
            ("merry", 3) => "Decorated torch",
            ("merry", 163) => "Decorated fountain",
            ("merry", 188) => "Gift box",
            ("merry", 216) => "Gift box lid",
            ("merry", 224) => "Christmas tree",
            ("merry", 245) => "Giant snowball",
            ("scarony", 3) => "Trapped flaming spirit",
            ("scarony", 245) => "Giant pumpkin",
            _ => return None,
        })
    }

    pub fn npc(&self, key: &str) -> Option<&str> {
        self.npc_names.get(key).map(String::as_str)
    }

    pub fn item(&self, id: u64) -> Option<&str> {
        self.items.get(&id).map(String::as_str)
    }

    pub fn candidates(&self, sprite: u64) -> &[u64] {
        self.variants
            .get(&sprite)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    pub fn model(&self, sprite: u64, image: bool) -> Option<&str> {
        let table = if image { &self.sprites } else { &self.models };
        let file = table.get(usize::try_from(sprite).ok()?)?;
        (sprite != 0 && !file.is_empty()).then_some(file)
    }
}

// Use the model as a visual hint. Several potion effects and spells share
// one model, so a filename must never be treated as a confirmed item type.
pub(super) fn model_name(path: &str) -> String {
    let stem = path
        .rsplit('/')
        .next()
        .unwrap_or(path)
        .split('.')
        .next()
        .unwrap_or_default();
    let mut text = String::new();
    let mut lower = false;
    for c in stem.chars() {
        if lower && c.is_uppercase() {
            text.push(' ');
        }
        lower = c.is_lowercase();
        text.push(if c == '_' { ' ' } else { c });
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::games::barony::events::{Kind, Object};

    fn test_catalog() -> Catalog {
        // Two shield skins correspond to one item. Two potions deliberately
        // share the same world model, independent of their inventory icons.
        let items: Index<Item> = serde_json::from_str(
            r#"{"items":{
            "test_shield":{"item_id":1,"third_person_model_index":1,"item_images":["a","b"]},
            "water":{"item_id":2,"third_person_model_index":3,"item_images":["c"]},
            "healing":{"item_id":3,"third_person_model_index":3,"item_images":["d"]}
        }}"#,
        )
        .unwrap();
        let mut data = Catalog {
            models: vec![
                "".into(),
                "".into(),
                "".into(),
                "models/items/PotionBlue.vox".into(),
            ],
            ..Default::default()
        };
        data.index(items.items, HashMap::new());
        data
    }

    #[test]
    fn ground_model_distinguishes_variants_from_ambiguous_types() {
        let data = test_catalog();
        let mut object = Object {
            kind: Kind::Item,
            sprite: Some(2),
            ..Default::default()
        };
        object.update_model(&data);
        assert_eq!(object.text("model_label"), Some("test shield"));
        assert_eq!(object.name_source(), Some("model"));
        assert!(!object.fields.contains_key("item_type"));

        object.sprite = Some(3);
        object.update_model(&data);
        assert_eq!(object.text("model_label"), Some("Potion Blue"));
        assert_eq!(object.fields["matching_item_types"], 2);
        // Missing files must never preserve a stale name or imply a type.
        object.update_model(&Catalog::default());
        assert_eq!(object.name_source(), None);
        assert!(!object.fields.contains_key("matching_item_types"));
    }

    #[test]
    fn a_model_can_describe_an_unknown_without_guessing_its_behavior() {
        let mut object = Object {
            sprite: Some(3),
            ..Default::default()
        };
        object.update_model(&test_catalog());
        assert_eq!(object.kind, Kind::Unknown);
        assert_eq!(object.text("model_label"), Some("Potion Blue"));
        assert!(!object.fields.contains_key("item_type"));
        object.fields.insert("flags_0_7".into(), 128.into());
        object.update_model(&test_catalog());
        assert_eq!(
            object.text("model_label"),
            None,
            "sprite indices use a different table"
        );
    }

    #[test]
    fn holiday_appearance_is_local_and_never_replaces_the_behavior() {
        let log = "[09-15-00] loading image './/themes/merry/images/system/title.png'...";
        let catalog = Catalog {
            theme: theme(log),
            ..Default::default()
        };
        let mut grave = Object {
            kind: Kind::Headstone,
            sprite: Some(224),
            ..Default::default()
        };
        grave.update_model(&catalog);
        assert_eq!(grave.text("theme_name"), Some("Christmas tree"));
        assert_eq!(grave.kind, Kind::Headstone);
        grave.update_model(&Catalog::default());
        assert_eq!(grave.text("theme_name"), None);
        assert_eq!(catalog.themed_name(188), Some("Gift box"));
        assert!(theme("[09-15-00] loading image './images/system/title.png'...").is_none());
    }
}

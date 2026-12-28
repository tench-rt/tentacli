//! Breakable props are ordinary entities. A diggable map cell has no UID.
use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;
use serde_json::{Value, json};

use super::catalog::{model_name, read};
use super::{Kind, Object, n};

#[derive(Default)]
pub(super) struct Breakables(BTreeMap<u32, Definition>);

#[derive(Deserialize)]
struct Definition {
    name: String,
    #[serde(default)]
    entity_lang_entry: u32,
    #[serde(skip)]
    label: String,
    #[serde(default)]
    override_editor_props: BTreeMap<String, i32>,
    #[serde(default)]
    gib_model: u32,
    #[serde(default)]
    sfx_break: Value,
}

impl Breakables {
    pub fn load(root: &Path) -> Self {
        let Some(mut data) = read(&root.join("data/entity_data.json"))
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        else {
            return Self::default();
        };
        let Ok(mut defs) = serde_json::from_value::<BTreeMap<u32, Definition>>(
            data.pointer_mut("/entities/collider_dmg_types")
                .map(Value::take)
                .unwrap_or_default(),
        ) else {
            return Self::default();
        };
        if let Some(bytes) = read(&root.join("lang/en.txt")) {
            for line in String::from_utf8_lossy(&bytes).lines() {
                let Some((id, text)) = line.split_once(' ') else {
                    continue;
                };
                let Ok(id) = id.parse::<u32>() else { continue };
                for def in defs
                    .values_mut()
                    .filter(|d| d.entity_lang_entry == id && id != 0)
                {
                    def.label = text.trim_end_matches('#').trim().to_owned();
                }
            }
        }
        Self(defs)
    }

    // colliderAssignProperties applies overrides after reading editor sprite
    // 179. Heights and directional offsets are in quarter world units.
    pub fn place(&self, object: &mut Object, attrs: &[i32; 11]) {
        let id = attrs[10] as u32;
        let def = self.0.get(&id);
        let property = |name: &str, fallback| {
            def.and_then(|d| d.override_editor_props.get(name).copied())
                .unwrap_or(fallback)
        };
        let hp = property("hp", attrs[8]);
        object.kind = if hp > 0 {
            Kind::Breakable
        } else {
            Kind::Decoration
        };
        object.sprite = u64::try_from(property("model", attrs[0]))
            .ok()
            .filter(|m| *m != 0);
        object.fields.insert(
            "z".into(),
            (7.5 - f64::from(property("height", attrs[2])) * 0.25).into(),
        );
        if let Some((x, y)) = object.position.as_mut() {
            let (dx, dy) = match attrs[1] {
                0 => ("east_x", "east_y"),
                2 => ("south_x", "south_y"),
                4 => ("west_x", "west_y"),
                6 => ("north_x", "north_y"),
                _ => ("", ""),
            };
            *x += f64::from(property(dx, attrs[3])) * 0.25;
            *y += f64::from(property(dy, attrs[4])) * 0.25;
        }
        object.fields.insert(
            "diggable".into(),
            (property("diggable", attrs[9]) != 0).into(),
        );
        object.fields.insert("breakable".into(), (hp > 0).into());
        if hp > 0 {
            object.fields.insert("max_hp".into(), hp.into());
        }
        object.fields.insert("collider_type".into(), id.into());
        if let Some(def) = def.filter(|_| id != 0) {
            let label = if def.label.is_empty() || def.label == "wall" {
                model_name(&def.name)
            } else {
                def.label.clone()
            };
            object
                .fields
                .insert("name".into(), format!("{label} [map]").into());
        }
    }

    pub fn snapshot(&self, object: &mut Object, row: &mut Value) {
        let Some(marker) = n(row, "skill_2").map(|v| v as u32 as i32) else {
            return;
        };
        if marker >= 0 || marker as u8 != 25 {
            return;
        }
        // net.cpp clientActions packs the collider type and spell event above
        // behavior byte 25. The latter is not a second entity or a model ID.
        let id = (marker as u32 >> 8) & 0xff;
        row["collider_type"] = id.into();
        row["collider_event"] = ((marker as u32 >> 16) & 0xff).into();
        object.fields.insert("collider_type".into(), id.into());
        object
            .fields
            .insert("collider_event".into(), row["collider_event"].clone());
        if let Some(def) = self.0.get(&id) {
            object
                .fields
                .insert("collider_name".into(), def.name.as_str().into());
            if def
                .override_editor_props
                .get("hp")
                .is_some_and(|&hp| hp > 0)
            {
                object.kind = Kind::Breakable;
                object.fields.insert("breakable".into(), true.into());
                object
                    .fields
                    .insert("max_hp".into(), def.override_editor_props["hp"].into());
            }
        }
    }

    // The health-bar name belongs to the target, unlike BREK's UID, which
    // identifies released gold or an item. Never classify a named monster
    // just because a player gave it the same name as a prop.
    pub fn health(&self, object: &mut Object, row: &Value) {
        if !matches!(
            object.kind,
            Kind::Unknown | Kind::Decoration | Kind::Breakable
        ) {
            return;
        }
        let Some(name) = row["name"].as_str().filter(|s| !s.is_empty()) else {
            return;
        };
        let matches: Vec<_> = self
            .0
            .iter()
            .filter(|(id, d)| {
                **id != 0
                    && d.label.eq_ignore_ascii_case(name)
                    && d.override_editor_props
                        .get("hp")
                        .is_none_or(|&hp| row["max_hp"] == hp)
            })
            .collect();
        if matches.is_empty() {
            // ENHP is still useful when no optional installation is available.
            object.kind = match name.to_ascii_lowercase().as_str() {
                "door" | "iron door" => Kind::Door,
                "chest" | "gift box" => Kind::Chest,
                "chair" | "table" | "bed" | "bunk bed" | "podium" => Kind::Furniture,
                "wall" | "web" | "jar" | "basket" | "casket" | "cage" | "urn" | "sack"
                | "sarcophagus" | "pot" | "cart" | "pallet" | "crate" | "tent" | "reliquary"
                | "bulb" | "iron maiden" | "wheelbarrow" | "crystal" | "cabinet" | "capsule"
                | "barrel" | "keg" | "stump" | "shrub" | "mushroom" | "footlocker"
                | "weapon rack" => Kind::Breakable,
                _ => return,
            };
        } else {
            object.kind = Kind::Breakable;
        }
        if object.kind == Kind::Breakable {
            object.fields.insert("breakable".into(), true.into());
            if let [(id, def)] = matches.as_slice() {
                object.fields.insert("collider_type".into(), json!(id));
                if object.sprite.is_none()
                    && let Some(&sprite) =
                        def.override_editor_props.get("model").filter(|&&m| m > 0)
                {
                    object.sprite = Some(sprite as u64);
                    object
                        .fields
                        .insert("model_source".into(), "health_bar".into());
                    if let Some(height) = def.override_editor_props.get("height") {
                        object
                            .fields
                            .insert("z".into(), (7.5 - f64::from(*height) * 0.25).into());
                    }
                }
            }
        }
        object
            .fields
            .insert("type_source".into(), "health_bar".into());
    }

    // The local definition may list a single sound or several alternatives.
    // Shared debris can narrow a type without identifying one exact model.
    pub fn shattered(&self, sprite: u64, sound: u64) -> Option<(Vec<&str>, Option<u64>)> {
        if self.0.is_empty() {
            // Distinctive v5.0.2 debris/sound pairs for captures shared
            // without a local installation. Model IDs refer to the whole prop.
            let (name, model) = match (sprite, sound) {
                (1340, 67) => ("sarcophagus", 1339),
                (1322, 67) => ("stump", 1321),
                (1324, 658) => ("jar", 1323),
                _ => return None,
            };
            return Some((vec![name], Some(model)));
        }
        let matches: Vec<_> = self
            .0
            .values()
            .filter(|d| {
                sprite != 0
                    && u64::from(d.gib_model) == sprite
                    && (d.sfx_break.as_u64() == Some(sound)
                        || d.sfx_break
                            .as_array()
                            .is_some_and(|ids| ids.iter().any(|id| id.as_u64() == Some(sound))))
            })
            .collect();
        if matches.is_empty() {
            return None;
        }
        let mut names: Vec<_> = matches
            .iter()
            .map(|d| {
                if d.label.is_empty() {
                    d.name.as_str()
                } else {
                    d.label.as_str()
                }
            })
            .collect();
        names.sort_unstable();
        names.dedup();
        let model = if let [def] = matches.as_slice() {
            def.override_editor_props
                .get("model")
                .copied()
                .filter(|m| *m > 0)
                .map(|m| m as u64)
        } else {
            None
        };
        Some((names, model))
    }

    pub fn fragments(&self, sprite: u64) -> Option<&str> {
        // Several kinds of wooden props use the same splinters. Do not
        // silently turn every wood fragment into a barrel.
        let mut labels = self
            .0
            .values()
            .filter(|d| u64::from(d.gib_model) == sprite && sprite != 0)
            .map(|d| d.label.as_str());
        let first = labels.next()?;
        (!first.is_empty() && labels.all(|n| n == first)).then_some(first)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{EventTracker, Kind, Opcode};
    use super::*;
    use serde_json::json;
    use std::time::Instant;

    #[test]
    fn only_a_complete_reliable_impact_pair_locates_the_target() {
        for (next, expected) in [(12, Some((200.0, 88.0))), (13, None)] {
            let mut tr = EventTracker::default();
            let now = Instant::now();
            let mut hit =
                json!({"sender":0,"sequence":11,"packet":{"sound":28,"volume":64,"x":200,"y":88}});
            tr.observe(Opcode::SNDP, &mut hit, now);
            let mut hp = json!({"sender":0,"sequence":next,"packet":{"uid":81,"hp":5,"max_hp":15,"old_hp":10,"name":"barrel"}});
            tr.observe(Opcode::ENHP, &mut hp, now);
            assert_eq!(tr.objects[&81].kind, Kind::Breakable);
            assert_eq!(tr.objects[&81].position, expected);
        }
    }

    #[test]
    fn local_collision_table_overrides_placement_without_mistaking_debris_for_a_model() {
        let mut table = Breakables::default();
        for (id, name, model) in [(22, "cart", 1356), (38, "barrel", 1316)] {
            let mut def: Definition = serde_json::from_value(json!({"name":name,"gib_model":187,
                "override_editor_props":{"model":model,"hp":15,"height":-2,"east_x":-12}}))
            .unwrap();
            def.label = name.into();
            table.0.insert(id, def);
        }
        let mut attrs = [0; 11];
        attrs[10] = 38;
        let mut object = Object {
            position: Some((40., 24.)),
            ..Default::default()
        };
        table.place(&mut object, &attrs);
        assert_eq!(object.kind, Kind::Breakable);
        assert_eq!(object.sprite, Some(1316));
        assert_eq!(object.position, Some((37., 24.)));
        assert_eq!(object.fields["z"], 8.);
        assert_eq!(object.fields["max_hp"], 15);
        assert!(table.fragments(187).is_none());
        let mut mob = Object {
            kind: Kind::Monster,
            ..Default::default()
        };
        table.health(&mut mob, &json!({"name":"cart","max_hp":15}));
        assert_eq!(mob.kind, Kind::Monster);
    }

    #[test]
    fn packed_collider_does_not_replace_a_monsters_behavior() {
        let table = Breakables::default();
        let mut object = Object::default();
        let marker = 0x80000000_u32 | (7 << 16) | (38 << 8) | 25;
        let mut row = json!({"skill_2":marker});
        table.snapshot(&mut object, &mut row);
        assert_eq!(row["collider_type"], 38);
        assert_eq!(row["collider_event"], 7);
        let mut monster = json!({"skill_2":(-4_i32) as u32});
        table.snapshot(&mut object, &mut monster);
        assert!(monster.get("collider_type").is_none());
    }
}

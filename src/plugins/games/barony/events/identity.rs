//! Resolve names and party membership without sending inspection requests.
use serde_json::{Value, json};

use super::LOBBY_SLOTS;
use super::catalog::{Catalog, model_name};
use super::{EventTracker, Kind, Object, Opcode, monster_name, n};

impl EventTracker {
    pub(super) fn name<'a>(&'a self, object: &'a Object) -> &'a str {
        object
            .number("player_slot")
            .and_then(|s| self.names.get(s as usize)?.as_deref())
            .or_else(|| object.text("theme_name"))
            .or_else(|| object.text("name"))
            .or_else(|| object.number("monster_type").and_then(monster_name))
            .or_else(|| object.text("model_label"))
            .unwrap_or_default()
    }

    pub(super) fn row_name(&self, object: &Object) -> String {
        let role = object.role();
        let name = self.name(object);
        if role == Kind::Vendor {
            let category = object.text("shop_category").unwrap_or("Shopkeeper");
            let title = if name.is_empty() || name == "Shopkeeper" {
                category.to_owned()
            } else {
                format!("{name} · {category}")
            };
            return format!("Vendor · {title}");
        }
        if role == Kind::Item && name.is_empty() && object.text("released_by").is_some() {
            if object.text("released_by") == Some("gravity_reset") {
                return "Dropped item · table or trap".into();
            }
            return if object.text("released_by") == Some(Opcode::BELI) {
                "Dropped item · bell".into()
            } else {
                "Dropped item · broken container".into()
            };
        }
        if role == Kind::Loot {
            return match object.text("released_by") {
                Some(Opcode::BELI) => "Item or gold · bell".into(),
                _ => "Item or gold · broken container".into(),
            };
        }
        if role == Kind::Breakable {
            return if name.is_empty() {
                "Breakable".into()
            } else {
                format!("Breakable · {name}")
            };
        }
        if role == Kind::Follower {
            let species = object
                .number("monster_type")
                .and_then(monster_name)
                .or_else(|| object.text("model_label"));
            let name = match species {
                Some(species) if !name.is_empty() && !species.eq_ignore_ascii_case(name) => {
                    format!("{name} · {species}")
                }
                Some(species) => object.held_weapon().map_or_else(
                    || species.to_owned(),
                    |weapon| format!("{species} · {weapon}"),
                ),
                _ if name.is_empty() => "Follower".into(),
                _ => name.to_owned(),
            };
            if let Some(slot) = object.number("leader_slot") {
                return match self.names[slot as usize].as_deref() {
                    Some(owner) => format!("{name} · {owner}"),
                    None => format!("{name} · Player {slot}"),
                };
            }
            return name;
        }
        if role == Kind::Ghost && !name.is_empty() {
            return format!("{name} [ghost]");
        }
        if role == Kind::Player
            && self.player.is_some()
            && self.player == object.number("player_slot")
        {
            return if name.is_empty() {
                "You".into()
            } else {
                format!("{name} [you]")
            };
        }
        if !name.is_empty() {
            if role == Kind::Monster
                && let Some(species) = object.text("model_label")
                && !species.eq_ignore_ascii_case(name)
            {
                return format!("{name} · {species}");
            }
            return name.to_owned();
        }
        if role == Kind::Unknown {
            if object.fields.contains_key("possible_types") {
                return "Gate / spear trap [sound]".to_owned();
            }
            // A delta without a snapshot may be the only evidence for a UID.
            if let Some(skills) = object.fields.get("skills").and_then(Value::as_object)
                && let Some((index, value)) = skills.iter().next()
            {
                return format!("ENTS · skill[{index}] = {value}");
            }
            if let Some(sprite) = object.sprite {
                return format!("Sprite {sprite}");
            }
            if let Some(first) = object.text("first_packet") {
                return format!("{first} · partial");
            }
        }
        if role.group() != role.label() {
            return role.label().to_owned();
        }
        String::new()
    }

    pub(super) fn resolve_name(&mut self, uid: u64) {
        let Some(object) = self.objects.get_mut(&uid) else {
            return;
        };
        if object.kind == Kind::Item
            && !object.fields.contains_key("item_type")
            && let Some(&hint) = self.map.fixed_items.get(&uid)
            && let Some(sprite) = object.sprite
            && super::LOCAL.candidates(sprite).contains(&hint)
            && let Some(name) = super::item_name(hint)
        {
            object
                .fields
                .insert("name".into(), format!("{name} [map]").into());
            object
                .fields
                .insert("name_source".into(), "local_map".into());
            object.fields.insert("map_item_type".into(), hint.into());
        }
        if !matches!(object.kind, Kind::Monster | Kind::Vendor) {
            return;
        }
        self.roster.resolve(uid, object);
        if object.text("name").is_none()
            && let Some(name) = self.map.npc_names.get(&uid)
        {
            object.fields.insert("name".into(), name.as_str().into());
            object
                .fields
                .insert("name_source".into(), "local_map".into());
        }
    }

    pub(super) fn describe_leader(&self, object: &Object, row: &mut Value) {
        if let Some(slot) = object.number("leader_slot") {
            row["leader_slot"] = slot.into();
            if let Some(name) = &self.names[slot as usize] {
                row["leader_name"] = name.as_str().into();
            }
            if let Some(uid) = self.avatars[slot as usize] {
                row["leader_uid"] = uid.into();
            }
        }
    }
}

impl Object {
    pub(super) fn text(&self, key: &str) -> Option<&str> {
        self.fields.get(key)?.as_str().filter(|s| !s.is_empty())
    }

    pub(super) fn number(&self, key: &str) -> Option<u64> {
        self.fields.get(key)?.as_u64()
    }

    pub(super) fn human_head(&self) -> bool {
        self.number("monster_type").is_none_or(|id| id == 1)
            && matches!(
                self.sprite,
                Some(
                    113..=117
                    | 125..=129
                    | 332
                    | 333
                    | 341..=346
                    | 354..=359
                    | 367..=372
                    | 380..=385,
                )
            )
    }

    fn held_weapon(&self) -> Option<&str> {
        // monster.hpp assigns index 7 to the weapon for humanoids.
        // The same index may be a limb on a different creature.
        if !self.human_head() {
            return None;
        }
        let part = self.fields.get("body_parts")?.get("7")?;
        if n(part, "flags")? & 1 != 0 {
            return None;
        }
        part.get("model_label")?.as_str().filter(|s| !s.is_empty())
    }

    pub(super) fn role(&self) -> Kind {
        if self.kind == Kind::Monster && self.fields.get("follower") == Some(&Value::Bool(true)) {
            Kind::Follower
        } else {
            self.kind
        }
    }

    pub(super) fn release(&mut self) {
        self.fields.remove("leader_slot");
        self.fields.insert("follower".into(), false.into());
    }

    pub(super) fn update_leader(&mut self, op: &str, row: &Value, player: Option<u64>) {
        // entity_shared.cpp aliases monsterAllyIndex to skill[42]. Zero
        // belongs to the host. A signed -1 (0xffffffff) detaches a follower.
        let slot = match op {
            Opcode::ENTS
                if n(row, "skill") == Some(42)
                    && matches!(self.kind, Kind::Monster | Kind::Unknown) =>
            {
                match n(row, "value") {
                    Some(slot) if slot < LOBBY_SLOTS as u64 => Some(slot),
                    Some(slot) if slot == u64::from(u32::MAX) => return self.release(),
                    _ => return,
                }
            }
            // Only the leader receives LEAD, NPCI and NPCU. A late health
            // update cannot undo an explicit release or transfer.
            Opcode::LEAD => player,
            Opcode::NPCI | Opcode::NPCU if !self.fields.contains_key("follower") => player,
            Opcode::LDEL if self.number("leader_slot").is_none_or(|s| Some(s) == player) => {
                return self.release();
            }
            _ => return,
        };
        self.kind = Kind::Monster;
        self.confirmed = true;
        self.fields.insert("follower".into(), true.into());
        if let Some(slot) = slot.filter(|&s| s < LOBBY_SLOTS as u64) {
            self.fields.insert("leader_slot".into(), slot.into());
        }
    }

    // During assignActions, the first ENTU may still contain the editor
    // monster ID. INVISIBLE + UPDATENEEDED, z=6 and unset behavior (-1)
    // distinguish it from a normal voxel ID. 0xffff means no model yet.
    pub(super) fn spawn_marker(row: &Value) -> Option<u32> {
        let sprite = u32::try_from(n(row, "sprite")?).ok()?;
        (n(row, "skill_2") == Some(u64::from(u32::MAX))
            && n(row, "flags_0_7")? & 0x14 == 0x14
            && super::f(row, "z") == Some(6.)
            && (sprite == 65535 || super::lmp::is_monster(sprite)))
        .then_some(sprite)
    }

    pub(super) fn resolve_fixture_model(&mut self) {
        if self.sprite.is_some() {
            return;
        }
        let sprite = match self.kind {
            Kind::Gate => 186,
            Kind::Fountain => 163,
            Kind::Sink => 164,
            Kind::SpearTrap => 282,
            _ => return,
        };
        self.sprite = Some(sprite);
        self.fields
            .insert("model_source".into(), "sound_and_state".into());
        self.update_model(&super::LOCAL);
    }

    pub(super) fn image_flag(&self) -> bool {
        self.number("flags_0_7")
            .is_some_and(|bits| bits & 0x80 != 0)
    }

    pub(super) fn name_source(&self) -> Option<&str> {
        if let Some(source) = self.text("name_source") {
            return Some(source);
        }
        if self.text("theme_name").is_some() {
            Some("local_theme")
        } else if self.fields.contains_key("item_type") {
            Some("item_type")
        } else if self.fields.contains_key("map_file") {
            Some("local_map")
        } else if self.text("name").is_none()
            && self.number("monster_type").and_then(monster_name).is_none()
            && self.text("model_label").is_some()
        {
            Some("model")
        } else {
            None
        }
    }

    pub(super) fn update_model(&mut self, catalog: &Catalog) {
        if self.fields.remove("map_item_type").is_some()
            && self.text("name_source") == Some("local_map")
        {
            self.fields.remove("name_source");
            self.fields.remove("name");
        }
        for key in [
            "model_file",
            "model_label",
            "matching_item_types",
            "theme",
            "theme_name",
            "themed_model_file",
        ] {
            self.fields.remove(key);
        }
        let Some(sprite) = self.sprite else { return };
        let image = self.image_flag();
        let path = catalog.model(sprite, image);
        if let Some(path) = path {
            self.fields.insert("model_file".into(), path.into());
        }
        if !image
            && !matches!(
                self.kind,
                Kind::Monster | Kind::Item | Kind::Player | Kind::Vendor
            )
            && let Some(label) = catalog.themed_name(sprite)
            && let Some(theme) = catalog.theme
        {
            let suffix = if self.fields.contains_key("map_file") {
                " [map]"
            } else {
                ""
            };
            self.fields
                .insert("theme_name".into(), format!("{label}{suffix}").into());
            self.fields.insert("theme".into(), theme.into());
            if let Some(path) = path {
                self.fields.insert(
                    "themed_model_file".into(),
                    format!("themes/{theme}/{path}").into(),
                );
            }
        }
        // Model evidence never populates the wire's item_type or monster_type.
        let label = match self.kind {
            Kind::Item if !image && !self.fields.contains_key("item_type") => {
                let candidates = catalog.candidates(sprite);
                if let [id] = candidates {
                    catalog.item(*id).map(str::to_owned)
                } else {
                    if !candidates.is_empty() {
                        self.fields
                            .insert("matching_item_types".into(), json!(candidates.len()));
                    }
                    path.map(model_name)
                }
            }
            Kind::Monster => path
                .and_then(|p| p.strip_prefix("models/creatures/"))
                .and_then(|rest| rest.split('/').next())
                .map(model_name),
            Kind::Unknown | Kind::Breakable | Kind::Decoration | Kind::Particle | Kind::Blood => {
                path.map(model_name)
            }
            _ => None,
        };
        if let Some(label) = label.filter(|s| !s.is_empty()) {
            self.fields.insert("model_label".into(), label.into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unnamed_human_can_show_visible_weapon_but_never_turn_it_into_a_name() {
        let tr = EventTracker::default();
        let mut ally = Object {
            kind: Kind::Monster,
            sprite: Some(344),
            ..Default::default()
        };
        ally.fields.insert("monster_type".into(), 1.into());
        ally.fields.insert("follower".into(), true.into());
        ally.fields.insert(
            "body_parts".into(),
            json!({"7":{"model_label":"Crossbow","flags":0}}),
        );
        assert!(tr.row_name(&ally).contains("Crossbow"));
        assert!(!ally.fields.contains_key("name"));
        ally.fields.insert(
            "body_parts".into(),
            json!({"7":{"model_label":"Crossbow","flags":1}}),
        );
        assert!(!tr.row_name(&ally).contains("Crossbow"));
        ally.fields.insert("name".into(), "Robin".into());
        assert!(tr.row_name(&ally).starts_with("Robin"));
    }
}

//! Identity-bearing interactions can arrive without a prior transform.
use super::{EventTracker, Kind, LOCAL, Object, Opcode, f, item_name, n};
use serde_json::{Value, json};
use std::time::Instant;

fn fixture(op: &str) -> Option<(Kind, u64, &'static str)> {
    Some(match op {
        Opcode::ASSO | Opcode::ASCL => (Kind::AssistShrine, 1484, "Assist shrine"),
        Opcode::DAED => (Kind::DaedalusShrine, 1481, "Daedalus shrine"),
        Opcode::CAUO | Opcode::CAUC => (Kind::Cauldron, 1622, "Cauldron"),
        Opcode::WRKO | Opcode::WRKC => (Kind::Workbench, 1617, "Workbench"),
        // Mailboxes and locks have more than one visual style.
        Opcode::MBXO | Opcode::MBXC => (Kind::Mailbox, 0, "Mailbox"),
        Opcode::LKEY => (Kind::WallLock, 0, "Wall lock"),
        Opcode::LEAF => (Kind::LeafPile, 1913, "Leaf pile"),
        Opcode::SIGN => (Kind::Sign, 0, "Sign"),
        _ => return None,
    })
}

pub(super) fn shop_category(id: u64) -> Option<&'static str> {
    // shops.hpp assigns 0..9 to ordinary shops. 10 is the mysterious trader.
    [
        "Arms and armor",
        "Hats",
        "Jewelry",
        "Books",
        "Potions",
        "Staves",
        "Food",
        "Hardware",
        "Hunting",
        "General store",
        "Mysterious shop",
    ]
    .get(id as usize)
    .copied()
}

impl EventTracker {
    pub(super) fn station_sound(&mut self, row: &mut Value, now: Instant) -> bool {
        // interface.cpp::stationOpenSound attaches the sound to the
        // player, not the station. A portable kit can play it as well.
        let (kind, model, name) = match (n(row, "sound"), n(row, "volume")) {
            (Some(774 | 775), Some(64)) => (Kind::Cauldron, 1622, "Cauldron"),
            (Some(421 | 424), Some(64)) => (Kind::Workbench, 1617, "Workbench"),
            _ => return false,
        };
        let Some(actor) = n(row, "uid") else {
            return false;
        };
        let Some(slot) = self.avatars.iter().position(|&id| id == Some(actor)) else {
            return false;
        };
        let Some((uid, at)) = self.map.station_users[slot].take() else {
            return false;
        };
        if now.saturating_duration_since(at) > super::CORRELATION {
            return false;
        }
        let near = self.objects.get(&actor).and_then(|o| o.position);
        let Some(object) = self.objects.get_mut(&uid) else {
            return false;
        };
        if object.number("interacting_uid") != Some(actor)
            || !matches!(object.kind, Kind::Station | Kind::Unknown) && object.kind != kind
        {
            return false;
        }
        if object.kind == Kind::Station {
            object.kind = kind;
            object.sprite = Some(model);
            object.fields.remove("possible_types");
            object
                .fields
                .insert("name".into(), format!("{name} [inferred]").into());
            object
                .fields
                .insert("source".into(), "station_user_and_sound".into());
            object
                .fields
                .insert("model_source".into(), "station_user_and_sound".into());
            object.update_model(&LOCAL);
        }
        object
            .fields
            .insert("evidence_sound_id".into(), row["sound"].clone());
        object.fields.insert("last_user_uid".into(), actor.into());
        if let Some((x, y)) = near {
            object
                .fields
                .insert("last_user_position".into(), json!({"x":x,"y":y}));
        }
        row["station_uid"] = uid.into();
        row["station_type"] = kind.label().into();
        row["event"] = json!({"type":"station.identified","object_uid":uid,"actor_uid":actor,
            "object_type":kind,"confidence":"inferred","evidence_sound_id":row["sound"]});
        true
    }

    pub(super) fn interaction(&mut self, op: &str, row: &mut Value) -> Option<bool> {
        if let Some(sprite) = n(row, "particle_sprite") {
            let image = op == Opcode::SPGB && n(row, "flags").unwrap_or(0) & 1 != 0;
            if let Some(path) = LOCAL.model(sprite, image) {
                row["particle_file"] = path.into();
            }
            // Only shadow tag, pinpoint, windgate and mushroom spell treat
            // this overloaded word as another UID (net.cpp SPPE/SPPL).
            if matches!(
                (op, n(row, "particle_type")),
                (Opcode::SPPE, Some(21 | 34)) | (Opcode::SPPL, Some(38 | 49))
            ) && let Some(id) = n(row, "optional_uid").filter(|&id| id > 0)
            {
                row["related_uid"] = id.into();
            }
            if op == Opcode::SPPE
                && n(row, "particle_type") == Some(1)
                && let Some(name) = LOCAL.breakables.fragments(sprite)
            {
                row["fragment_hint"] = name.into();
            }
        }
        if op == Opcode::SHPI {
            let flags = n(row, "shop_flags")?;
            row["identified"] = (flags & 1 != 0).into();
            row["buyback"] = (flags & 2 != 0).into();
            row["extra_consumable"] = (flags & 4 != 0).into();
            row["trading_requirement"] = (flags >> 4).into();
            if let Some(label) = n(row, "item_type").and_then(item_name) {
                row["item_name"] = label.into();
            }
            if let Some(uid) = self.vendor {
                row["vendor_uid"] = uid.into();
                self.describe_entity(row, uid);
            }
            return Some(false);
        }

        let uid = n(row, "uid")?;
        if self.removed.contains(&uid) {
            return None;
        }
        if let Some((kind, model, name)) = fixture(op) {
            let object = self.entity_mut(uid)?;
            object.identify(kind, model, name);
            let state = match op {
                Opcode::DAED => "activated",
                Opcode::LEAF => "scattered",
                Opcode::SIGN => "read",
                Opcode::LKEY => "key requested",
                Opcode::ASCL | Opcode::WRKC | Opcode::CAUC | Opcode::MBXC => "closed",
                _ => "opened",
            };
            if let Some(key) = row["key"].as_str() {
                object.fields.insert("sign_key".into(), key.into());
                object
                    .fields
                    .insert("name".into(), format!("Sign · {key}").into());
            }
            object.fields.insert("state".into(), state.into());
            row["state"] = state.into();
        } else {
            match op {
                Opcode::SHOP | Opcode::SHPC => {
                    let open = op == Opcode::SHOP;
                    let object = self.entity_mut(uid)?;
                    object.kind = Kind::Vendor;
                    object.confirmed = true;
                    object.fields.insert("shop_open".into(), open.into());
                    if open {
                        if let Some(name) = row["name"].as_str().filter(|s| !s.is_empty()) {
                            object.fields.insert("name".into(), name.into());
                            object.fields.insert("name_source".into(), "SHOP".into());
                        }
                        if let Some(id) = n(row, "shop_type") {
                            object.fields.insert("shop_type".into(), id.into());
                            if let Some(label) = shop_category(id) {
                                object.fields.insert("shop_category".into(), label.into());
                                row["shop_category"] = label.into();
                            }
                        }
                        self.vendor = Some(uid);
                    } else if self.vendor == Some(uid) {
                        self.vendor = None;
                    }
                }
                Opcode::ATTI | Opcode::GHOI => {
                    let object = self.entity_mut(uid)?;
                    object.kind = Kind::Item;
                    object.confirmed = true;
                    object.position = f(row, "x").zip(f(row, "y"));
                    object.copy(row, &["z", "vel_x", "vel_y", "vel_z", "follow_uid"]);
                    object.update_model(&LOCAL);
                }
                Opcode::BREK | Opcode::BELI => {
                    // Both tags release gold or an item. The UID is the
                    // contents, not the destroyed prop or the bell.
                    let object = self.entity_mut(uid)?;
                    if object.kind == Kind::Unknown {
                        object.kind = Kind::Loot;
                        object
                            .fields
                            .insert("possible_types".into(), json!(["Item", "Gold"]));
                    }
                    object.fields.insert("released_by".into(), op.into());
                }
                Opcode::BUBL if matches!(n(row, "dialogue_type"), Some(2 | 3)) => {
                    // Scripted signs can borrow the grave dialogue style.
                    // Preserve a previously known entity instead of replacing it.
                    let object = self.entity_mut(uid)?;
                    if object.kind == Kind::Unknown {
                        if n(row, "dialogue_type") == Some(2) {
                            object.identify(Kind::Headstone, 224, "Headstone");
                        } else {
                            object.identify(Kind::Sign, 0, "Sign");
                        }
                        object.confirmed = false;
                        object
                            .fields
                            .insert("type_source".into(), "dialogue_style".into());
                    }
                }
                Opcode::GHFS => {
                    let object = self.entity_mut(uid)?;
                    if object.kind == Kind::Unknown {
                        object.kind = Kind::Ghost;
                    }
                    object.merge(Opcode::ENFS, row);
                }
                // Effects, callouts and dialogue are references, not spawns.
                _ => return None,
            }
        }
        self.describe_entity(row, uid);
        Some(true)
    }
}

impl Object {
    fn identify(&mut self, kind: Kind, model: u64, name: &str) {
        if self.kind == Kind::Unknown || self.kind != kind && self.fields.contains_key("map_file") {
            *self = Self::default();
        }
        if self.kind == Kind::Station || self.text("source") == Some("station_user_and_sound") {
            for field in ["possible_types", "name", "source", "model_source"] {
                self.fields.remove(field);
            }
        }
        self.kind = kind;
        self.confirmed = true;
        self.fields.entry("name").or_insert_with(|| name.into());
        if self.sprite.is_none() && model != 0 {
            self.sprite = Some(model);
            self.fields
                .insert("model_source".into(), "interaction".into());
            self.update_model(&LOCAL);
        }
    }
}

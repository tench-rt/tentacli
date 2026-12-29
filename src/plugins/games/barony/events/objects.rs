//! Object Observer and the packet filters share the live decoder's UID table.
//! The labels copied into packets describe the object at observation time.
use serde_json::{Value, json};
use std::time::Instant;

use super::{
    EventTracker, Kind, LOCAL, MAX_ENTITIES, Object, Opcode, add_position, f, item_name, kind, n,
    payload,
};
use crate::client::prelude::{ObjectRow, ObjectSource};

// Player slots, sprites, item types and the level's UID counter are not entities.
// Zero is absent. entity.cpp and actplayer.cpp use negative placeholders
// such as -3 for local effects. UIDs arrive as big-endian unsigned words.
fn valid_uid(id: u64) -> bool {
    id > 0 && id <= i32::MAX as u64
}

fn is_id(key: &str, id: u64) -> bool {
    if key == "landmark_id" {
        return super::launchers::is_site(id);
    }
    if key == "map_object_id" {
        return super::maps::unlinked(id);
    }
    if key == "wall_id" {
        return super::walls::is_wall(id);
    }
    valid_uid(id)
        && matches!(
            key,
            "uid"
                | "object_uid"
                | "actor_uid"
                | "player_uid"
                | "owner_uid"
                | "leader_uid"
                | "vendor_uid"
                | "boulder_uid"
                | "station_uid"
                | "plate_uid"
                | "exit_uid"
                | "trap_uid"
                | "last_projectile_uid"
                | "released_uids"
                | "interacting_uid"
                | "follow_uid"
                | "related_uid"
                | "target_uid"
                | "target_uids"
                | "bodypart_uids"
                | "possible_trigger_uid"
        )
}

impl EventTracker {
    pub(in super::super) fn source() -> ObjectSource {
        ObjectSource {
            list: |ctx| {
                let Some(tracker) = ctx.get::<Self>() else {
                    return Vec::new();
                };
                tracker
                    .objects
                    .iter()
                    .map(|(&id, object)| ObjectRow {
                        id,
                        kind: object.role().group(),
                        name: tracker.row_name(object),
                        position: object
                            .position
                            .zip(object.fields.get("z").and_then(Value::as_f64))
                            .map(|((x, y), z)| [x as f32, y as f32, z as f32]),
                    })
                    .chain(tracker.map.walls.rows())
                    .collect()
            },
            inspect: |ctx, id| {
                let tracker = ctx.get::<Self>()?;
                if super::walls::is_wall(id) {
                    return tracker.map.walls.inspect(id);
                }
                let object = tracker.objects.get(&id)?;
                let mut row = Value::Object(object.fields.clone());
                if super::launchers::is_site(id) {
                    row["landmark_id"] = id.into();
                } else if super::maps::unlinked(id) {
                    row["map_object_id"] = id.into();
                } else {
                    row["uid"] = id.into();
                }
                row["object_type"] = object.role().label().into();
                row["object_group"] = object.role().group().into();
                tracker.describe_leader(object, &mut row);
                row["name"] = tracker.name(object).into();
                row["display_name"] = tracker.row_name(object).into();
                if let Some(source) = object.name_source() {
                    row["name_source"] = source.into();
                }
                if let Some(flags) = object.fields.get("flags_0_7").and_then(Value::as_u64) {
                    let bits = flags
                        | (row["flags_8_15"].as_u64().unwrap_or_default() << 8)
                        | (row["flags_16_23"].as_u64().unwrap_or_default() << 16);
                    row["active_flags"] = json!(
                        (0..24)
                            .filter(|bit| bits & (1 << bit) != 0)
                            .filter_map(super::flag_name)
                            .collect::<Vec<_>>()
                    );
                }
                if let Some((x, y)) = object.position {
                    row["x"] = x.into();
                    row["y"] = y.into();
                }
                if let Some(sprite) = object.sprite {
                    row["sprite"] = sprite.into();
                }
                if let Some(tick) = object.tick {
                    row["server_ticks"] = tick.into();
                }
                if !object.confirmed && object.kind != Kind::Unknown {
                    row["confidence"] = "inferred".into();
                }
                Some(row)
            },
            is_id,
            type_label: |key, value| {
                (key == "object_type")
                    .then(|| super::type_label(&Value::from(value)))
                    .flatten()
            },
        }
    }

    pub(super) fn entity_mut(&mut self, uid: u64) -> Option<&mut Object> {
        if !valid_uid(uid)
            || self.removed.contains(&uid)
            || (self.objects.len() >= MAX_ENTITIES && !self.objects.contains_key(&uid))
        {
            return None;
        }
        Some(self.objects.entry(uid).or_default())
    }

    pub(super) fn snapshot(&mut self, v: &mut Value) {
        let Some((uid, position)) = n(v, "uid").zip(f(v, "x").zip(f(v, "y"))) else {
            return;
        };
        let tick = n(v, "server_ticks").map(|t| t as u32);
        let previous = self.objects.get(&uid);
        if self.removed.contains(&uid)
            || previous
                .and_then(|o| o.tick)
                .zip(tick)
                // The server tick counter wraps. Compare the signed distance.
                .is_some_and(|(a, b)| (b.wrapping_sub(a) as i32) < 0)
        {
            v["stale_entity_update"] = true.into();
            return;
        }
        if !valid_uid(uid) {
            return;
        }
        let predicted = previous.is_some_and(|o| o.fields.contains_key("map_file"));
        if previous.is_none() || predicted {
            v["entered_view"] = true.into();
        } else if let Some(old) = previous.and_then(|o| o.position)
            && (position != old || f(v, "z") != previous.and_then(|o| o.fields.get("z")?.as_f64()))
        {
            v["moved"] = true.into();
        }
        let marker = Object::spawn_marker(v);
        let k = match marker {
            Some(35) => Kind::Vendor,
            Some(_) => Kind::Monster,
            None => kind(v),
        };
        if previous.is_none_or(|o| o.tick.is_none()) {
            self.locate_room(uid, k, position);
        }
        // A ghost keeps the player slot in the low byte. Higher bytes are
        // animation and cosmetic state, not part of the slot number.
        let slot = match k {
            Kind::Player => n(v, "skill_2"),
            Kind::Ghost => n(v, "skill_2").map(|word| word & 0xff),
            _ => None,
        }
        .filter(|&s| s < self.avatars.len() as u64);
        let Some(object) = self.entity_mut(uid) else {
            return;
        };
        if predicted {
            *object = Object::default();
        }
        let old_model = (object.kind, object.sprite, object.image_flag());
        // ENTU replaces the transform, but HP, equipment and skills arrive in
        // independent packets and remain valid across movement updates.
        if k != Kind::Unknown || object.kind == Kind::Unknown {
            object.kind = k;
            object.confirmed = k != Kind::Unknown;
            if object.confirmed {
                object.fields.remove("possible_types");
                object.fields.remove("evidence_sound_id");
            }
        }
        object.position = Some(position);
        if let Some(editor) = marker {
            if editor != 65535 {
                v["editor_sprite"] = editor.into();
                object.fields.insert("editor_sprite".into(), editor.into());
            }
            object.sprite = None;
            object.fields.insert("awaiting_model".into(), true.into());
        } else {
            object.fields.remove("awaiting_model");
            object.sprite = n(v, "sprite");
        }
        object.tick = tick;
        object.copy(
            v,
            &[
                "z",
                "size_x",
                "size_y",
                "scale_x",
                "scale_y",
                "scale_z",
                "yaw",
                "pitch",
                "roll",
                "focal_x",
                "focal_y",
                "focal_z",
                "skill_2",
                "flags_0_7",
                "flags_8_15",
                "flags_16_23",
                "vel_x",
                "vel_y",
                "vel_z",
            ],
        );
        if k == Kind::Decoration {
            LOCAL.breakables.snapshot(object, v);
        }
        if k == Kind::Vendor {
            object.fields.insert("monster_type".into(), 20.into());
        }
        // A full ENTU supersedes the flag deltas collected before a transform.
        object.fields.remove("flags");
        if old_model != (object.kind, object.sprite, object.image_flag()) {
            object.update_model(&LOCAL);
        }
        if let Some(slot) = slot {
            v["player_slot"] = slot.into();
            object.fields.insert("player_slot".into(), slot.into());
            if k == Kind::Player {
                self.avatars[slot as usize] = Some(uid);
            }
        }
    }

    pub(super) fn remove_entity(&mut self, v: &mut Value) {
        let Some(uid) = n(v, "uid").filter(|&id| valid_uid(id)) else {
            return;
        };
        if let Some(o) = self.objects.remove(&uid) {
            v["object_type"] = o.role().label().into();
            self.describe_leader(&o, v);
            if !self.name(&o).is_empty() {
                v["object_name"] = self.name(&o).into();
            }
            v["event"]["object_type"] = json!(o.role());
            if let Some(model) = o.text("model_file") {
                v["model_file"] = model.into();
            }
            if o.kind == Kind::Breakable
                && o.fields
                    .get("hp")
                    .and_then(Value::as_i64)
                    .is_some_and(|hp| hp <= 0)
            {
                v["event"]["type"] = "breakable.destroyed".into();
                v["event"]["description"] = "Breakable destroyed".into();
            }
            add_position(&mut v["event"], &o);
        }
        if self.vendor == Some(uid) {
            self.vendor = None;
        }
        for slot in &mut self.avatars {
            if *slot == Some(uid) {
                *slot = None;
            }
        }
        if self.removed.len() < MAX_ENTITIES {
            self.removed.insert(uid);
        }
        if self.last_switch.is_some_and(|(id, _)| id == uid) {
            self.last_switch = None;
        }
    }

    pub(super) fn describe_entity(&self, v: &mut Value, uid: u64) {
        if let Some(object) = self.objects.get(&uid) {
            v["object_type"] = object.role().label().into();
            self.describe_leader(object, v);
            if (v["entered_view"] == true
                || v.get("sprite").is_some() && v.get("server_ticks").is_none())
                && let Some(model) = object.text("model_file")
            {
                v["model_file"] = model.into();
            }
            if let Some(source) = object.name_source() {
                v["name_source"] = source.into();
            }
            let name = self.name(object);
            if !name.is_empty() {
                v["object_name"] = name.into();
            }
        }
    }

    // Only the host's accepted updates may change the live list. Malformed or
    // repeated frames remain in Packets with their original field offsets.
    pub(in super::super) fn observe(&mut self, op: &str, value: &mut Value, now: Instant) -> bool {
        if value["sender"].as_u64().is_some_and(|sender| sender != 0) {
            return false;
        }
        self.annotate(op, value, now);
        if value["retransmission"] == true {
            return false;
        }
        let v = payload(value);
        if v["decoded"] == false || v["stale_entity_update"] == true {
            return false;
        }
        if let Some(changed) = self.interaction(op, v) {
            return changed;
        }
        match op {
            Opcode::ENTD | Opcode::RSTR | Opcode::STRT => true,
            Opcode::MSGS if v["event"]["type"] == "party.exit_requested" => true,
            Opcode::SNEL if v["station_uid"].is_number() => {
                if let Some(actor) = n(v, "uid") {
                    self.describe_entity(v, actor);
                }
                true
            }
            Opcode::SNDP | Opcode::SNEL if v["event"].get("evidence_sound_id").is_some() => {
                if let Some(uid) = n(&v["event"], "object_uid") {
                    self.describe_entity(v, uid);
                }
                true
            }
            Opcode::GOTP
            | Opcode::KPAL
            | Opcode::PNGU
            | Opcode::PNGR
            | Opcode::PING
            | Opcode::GPPU => false,
            Opcode::LVLC | Opcode::LVLR => {
                v["event"]["type"] != "level.snapshot" || self.retry_layout()
            }
            Opcode::MAPT | Opcode::WALC | Opcode::WALD | Opcode::WACD => {
                self.map.walls.update(op, v)
            }
            Opcode::DISC => {
                if let Some(slot) = n(v, "player").filter(|&id| id < self.avatars.len() as u64) {
                    if let Some(name) = self.names[slot as usize].take() {
                        v["player_name"] = name.into();
                    }
                    for object in self.objects.values_mut() {
                        if object.fields.get("leader_slot").and_then(Value::as_u64) == Some(slot) {
                            object.release();
                        }
                    }
                    if let Some(id) = self.avatars[slot as usize].take() {
                        v["player_uid"] = id.into();
                        v["object_type"] = Kind::Player.label().into();
                        self.objects.remove(&id);
                    }
                }
                true
            }
            Opcode::STAT => {
                if let Some(players) = v["players"].as_array_mut() {
                    for (slot, row) in players.iter_mut().enumerate() {
                        self.player_update(slot as u64, op, row);
                    }
                }
                true
            }
            Opcode::ENSM => {
                if let Some(updates) = v["ensemble_updates"].as_array_mut() {
                    for row in updates {
                        if let Some(slot) = n(row, "player") {
                            self.player_update(slot, op, row);
                        }
                    }
                }
                false
            }
            _ => self.observe_update(op, v),
        }
    }

    fn observe_update(&mut self, op: &str, v: &mut Value) -> bool {
        match n(v, "uid") {
            Some(uid) => {
                if self.removed.contains(&uid) {
                    v["stale_entity_update"] = true.into();
                    return false;
                }
                let changed = match op {
                    Opcode::ENTU => true,
                    Opcode::ENTS
                    | Opcode::ENTF
                    | Opcode::ENFS
                    | Opcode::ENTB
                    | Opcode::BDYI
                    | Opcode::ENTA
                    | Opcode::ENSF
                    | Opcode::EFFE
                    | Opcode::ENHP
                    | Opcode::SUMM
                    | Opcode::LEAD
                    | Opcode::LDEL
                    | Opcode::NPCI
                    | Opcode::NPCU
                    | Opcode::ITMU
                    | Opcode::CHST => {
                        let first = !self.objects.contains_key(&uid);
                        if first && op == Opcode::LDEL {
                            return false;
                        }
                        let at_player_start = self.map.player_starts.contains(&uid);
                        let player = self.player;
                        let Some(object) = self.entity_mut(uid) else {
                            return false;
                        };
                        if object.fields.contains_key("map_file")
                            && matches!(
                                op,
                                Opcode::ENTA
                                    | Opcode::ITMU
                                    | Opcode::LEAD
                                    | Opcode::NPCI
                                    | Opcode::NPCU
                                    | Opcode::SUMM
                                    | Opcode::CHST
                            )
                        {
                            *object = Object::default();
                        }
                        if at_player_start
                            && op == Opcode::ENFS
                            && n(v, "skill") == Some(8)
                            && object.kind == Kind::Unknown
                        {
                            object.kind = Kind::Player;
                            object
                                .fields
                                .insert("type_source".into(), "player_start".into());
                        }
                        let old_model = (object.kind, object.sprite, object.image_flag());
                        object.merge(op, v);
                        object.update_leader(op, v, player);
                        if old_model != (object.kind, object.sprite, object.image_flag()) {
                            object.update_model(&LOCAL);
                        }
                        if first {
                            object.fields.insert("first_packet".into(), op.into());
                            v["entered_view"] = true.into();
                        }
                        true
                    }
                    _ => false,
                };
                if changed {
                    self.resolve_name(uid);
                }
                self.describe_entity(v, uid);
                changed
            }
            None => {
                let slot = match op {
                    Opcode::UPHP
                    | Opcode::UPMP
                    | Opcode::HNGR
                    | Opcode::GOLD
                    | Opcode::UDIE
                    | Opcode::UPEF
                    | Opcode::PMOV
                    | Opcode::GMOV
                    | Opcode::TELE
                    | Opcode::ITEM
                    | Opcode::ITEQ
                    | Opcode::MKIL
                    | Opcode::ARMR => self.player,
                    _ => n(v, "player").or_else(|| n(&v["event"], "actor_slot")),
                };
                slot.is_some_and(|slot| self.player_update(slot, op, v))
            }
        }
    }

    fn player_update(&mut self, slot: u64, op: &str, row: &mut Value) -> bool {
        if let Some(Some(name)) = self.names.get(slot as usize) {
            row["player_name"] = name.as_str().into();
        }
        // A slot acquires an entity UID only through a matching player ENTU.
        let Some(&Some(uid)) = self.avatars.get(slot as usize) else {
            return false;
        };
        let Some(object) = self.objects.get_mut(&uid) else {
            return false;
        };
        row["player_uid"] = uid.into();
        row["object_type"] = object.kind.label().into();
        match op {
            Opcode::STAT | Opcode::ATTR => object.copy(
                row,
                &[
                    "hp",
                    "max_hp",
                    "mp",
                    "max_mp",
                    "str",
                    "dex",
                    "con",
                    "int",
                    "per",
                    "chr",
                    "experience",
                    "level",
                ],
            ),
            Opcode::UPHP => object.copy(row, &["hp"]),
            Opcode::UPMP => object.copy(row, &["mp"]),
            Opcode::HNGR => object.copy(row, &["hunger"]),
            Opcode::GOLD => object.copy(row, &["gold"]),
            Opcode::UPEF => object.merge(op, row),
            Opcode::SHLD | Opcode::SNEK => {
                let key = if op == Opcode::SHLD {
                    "shield"
                } else {
                    "sneaking"
                };
                object
                    .fields
                    .insert(key.into(), (row["active"] != 0).into());
            }
            Opcode::PLYR | Opcode::JOIN => {}
            _ => return false,
        }
        true
    }
}

impl Object {
    pub(super) fn copy(&mut self, v: &Value, fields: &[&str]) {
        for &key in fields {
            if let Some(value) = v.get(key) {
                self.fields.insert(key.into(), value.clone());
            }
        }
    }

    pub(super) fn merge(&mut self, op: &str, v: &Value) {
        match op {
            Opcode::ENTA => {
                self.sprite = n(v, "sprite");
                self.fields.remove("awaiting_model");
                self.fields.remove("model_source");
                // The sprite can change independently of the entity behavior.
                if self.kind == Kind::Unknown {
                    self.kind = kind(v);
                    self.confirmed = self.kind != Kind::Unknown;
                    if self.kind == Kind::Unknown
                        && self
                            .sprite
                            .is_some_and(|id| matches!(id, 131 | 265 | 1063..=1067))
                    {
                        self.kind = Kind::Monster;
                        self.fields.insert("monster_type".into(), 2.into());
                        self.fields
                            .insert("type_source".into(), "rat_animation".into());
                    }
                }
            }
            Opcode::ENTS if n(v, "skill") == Some(2) => {
                self.fields.insert("skill_2".into(), v["value"].clone());
            }
            Opcode::ENTS | Opcode::ENFS | Opcode::ENTF | Opcode::ENSF => {
                let (group, index) = match op {
                    Opcode::ENTF => ("flags", "flag"),
                    Opcode::ENSF => ("stat_flags", "flag"),
                    Opcode::ENFS => ("float_skills", "skill"),
                    _ => ("skills", "skill"),
                };
                if let Some(id) = n(v, index) {
                    // ENTF indexes the packed bits from ENTU, least significant
                    // bit first (net.cpp). Without a snapshot only this bit is known.
                    if op == Opcode::ENTF
                        && let Some(&key) =
                            ["flags_0_7", "flags_8_15", "flags_16_23"].get(id as usize / 8)
                        && let Some(byte) = self.fields.get(key).and_then(Value::as_u64)
                    {
                        let bit = 1 << (id % 8);
                        let updated = if v["value"] == 0 {
                            byte & !bit
                        } else {
                            byte | bit
                        };
                        self.fields.insert(key.into(), updated.into());
                    } else {
                        self.fields.entry(group).or_insert_with(|| json!({}))[id.to_string()] =
                            v["value"].clone();
                    }
                }
                // A table or bear trap drops an item with consecutive
                // resets of itemNotMoving and itemNotMovingClient. Skill
                // 18 alone is ambiguous with a shopkeeper's category.
                if op == Opcode::ENTS
                    && self.kind == Kind::Unknown
                    && n(v, "skill") == Some(19)
                    && n(v, "value") == Some(0)
                    && self.fields.get("skills").and_then(|a| n(a, "18")) == Some(0)
                {
                    self.kind = Kind::Item;
                    self.fields
                        .insert("released_by".into(), "gravity_reset".into());
                    self.fields.insert("stationary".into(), false.into());
                }
                // actItem alone sets itemNotMoving (skill 18) on released
                // loot. Shopkeepers reuse index 18 for the store category.
                if op == Opcode::ENTS && n(v, "skill") == Some(18) {
                    if matches!(self.kind, Kind::Loot | Kind::Item)
                        && n(v, "value").is_some_and(|v| v <= 1)
                    {
                        self.kind = Kind::Item;
                        self.confirmed = true;
                        self.fields.remove("possible_types");
                        self.fields
                            .insert("stationary".into(), (v["value"] == 1).into());
                    } else if self.kind == Kind::Vendor
                        && let Some(id) = n(v, "value")
                        && let Some(label) = super::interactions::shop_category(id)
                    {
                        self.fields.insert("shop_type".into(), id.into());
                        self.fields.insert("shop_category".into(), label.into());
                    }
                }
                if self.kind == Kind::Pedestal
                    && op == Opcode::ENTS
                    && n(v, "skill") == Some(0)
                    && let Some(id) = n(v, "value").filter(|id| *id <= 4)
                {
                    self.fields.insert("occupied".into(), (id != 0).into());
                    self.fields.insert("placed_orb_type".into(), id.into());
                }
                if op == Opcode::ENTS
                    && matches!(
                        (self.kind, n(v, "skill")),
                        (Kind::AssistShrine, Some(0))
                            | (
                                Kind::Station | Kind::Cauldron | Kind::Workbench | Kind::Mailbox,
                                Some(6)
                            )
                    )
                {
                    self.fields.remove("interacting_uid");
                    self.copy(v, &["interacting_uid"]);
                }
                if let Some(state) = v["event"]["state"].as_str() {
                    self.fields.insert("state".into(), state.into());
                }
            }
            Opcode::ENTB => {
                if let Some(part) = n(v, "body_part") {
                    self.fields.entry("body_parts").or_insert_with(|| json!({}))
                        [part.to_string()] = {
                        let mut body = json!({"sprite":v["sprite"], "flags":v["flags"]});
                        if let Some(path) =
                            n(v, "sprite").and_then(|sprite| LOCAL.model(sprite, false))
                        {
                            body["model_file"] = path.into();
                            body["model_label"] = super::catalog::model_name(path).into();
                        }
                        body
                    };
                }
            }
            Opcode::BDYI => {
                self.fields.remove("bodypart_uids");
                self.copy(v, &["bodypart_uids"]);
            }
            Opcode::EFFE | Opcode::UPEF => {
                // Both effect snapshots replace the old strengths, even when
                // a zero count omits the strength list from the decoded JSON.
                self.fields.remove("effect_strengths");
                self.copy(
                    v,
                    &["active_effects", "low_duration_effects", "effect_strengths"],
                );
            }
            Opcode::ENHP => {
                LOCAL.breakables.health(self, v);
                if matches!(
                    self.kind,
                    Kind::Breakable | Kind::Door | Kind::Chest | Kind::Furniture
                ) && self.position.is_none()
                    && let Some(pos) = f(&v["impact"], "x").zip(f(&v["impact"], "y"))
                {
                    self.position = Some(pos);
                    self.fields
                        .insert("position_source".into(), "impact_sound".into());
                    self.fields.insert("evidence_sound_id".into(), 28.into());
                }
                if let Some(name) = v["name"].as_str().filter(|s| !s.is_empty())
                    && self.text("name_source") != Some("LEAD")
                {
                    self.fields.insert("name".into(), name.into());
                    self.fields.insert("name_source".into(), "ENHP".into());
                }
                self.copy(
                    v,
                    &["hp", "max_hp", "status_effects", "low_duration_effects"],
                );
            }
            Opcode::SUMM | Opcode::LEAD | Opcode::NPCI | Opcode::NPCU => {
                self.kind = if n(v, "monster_type") == Some(20) {
                    Kind::Vendor
                } else {
                    Kind::Monster
                };
                self.confirmed = true;
                self.copy(v, &["monster_type", "level", "hp", "max_hp"]);
                if op == Opcode::LEAD
                    && let Some(name) = v["name"].as_str().filter(|s| !s.is_empty())
                {
                    self.fields.insert("name_source".into(), "LEAD".into());
                    if let Some(key) = name.strip_prefix('$') {
                        self.fields.insert("special_npc".into(), key.into());
                        self.fields
                            .insert("name".into(), LOCAL.npc(key).unwrap_or(key).into());
                    } else {
                        self.fields.insert("name".into(), name.into());
                    }
                }
                if op == Opcode::SUMM {
                    self.position = f(v, "x").zip(f(v, "y"));
                }
            }
            Opcode::ITMU => {
                self.kind = Kind::Item;
                self.fields.remove("name_source");
                self.fields.remove("map_item_type");
                self.confirmed = true;
                self.copy(
                    v,
                    &[
                        "item_type",
                        "status",
                        "count",
                        "beatitude",
                        "identified",
                        "appearance",
                    ],
                );
                self.fields.remove("model_label");
                self.fields.remove("matching_item_types");
                if let Some(id) = n(v, "item_type") {
                    let label = item_name(id)
                        .map(str::to_owned)
                        .unwrap_or_else(|| format!("Item {id}"));
                    self.fields.insert("name".into(), label.into());
                }
            }
            Opcode::CHST => {
                self.kind = Kind::Chest;
                self.confirmed = true;
                self.copy(v, &["chest_type_flag"]);
            }
            _ => {}
        }
    }
}

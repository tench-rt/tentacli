use super::super::{level::types::region_at, opcodes::Opcode as Op};
use super::types::{Entry, Key, Tracker, int, link};
use crate::client::prelude::*;
use serde_json::{Value, json};

const ACTOR_STATE: &[&str] = &[
    "running",
    "flight_height",
    "flight_height_delta",
    "rail_speed",
    "rail_direction",
    "rope_holder_uid",
    "quality_of_life",
    "happiness",
    "recreation",
    "on_strike",
    "settler_seed",
    "settlement_uid",
    "gear",
    "work",
    "traits",
    "party_slot",
    "lost",
    "variant_id",
    "tameness",
    "grow_up_ms",
    "next_milk_ms",
    "has_orders",
    "manage_equipment",
    "strike_field",
    "hide_low_health",
    "on_mission",
    "mission_complete",
    "slot",
    "character_id",
    "look",
    "spawned",
    "pvp",
    "dead",
    "team",
    "respawn_ms",
    "protection_ms",
    "mob_uid",
    "mob_id",
    "mob",
    "direction",
    "facing",
    "move_x",
    "move_y",
    "movement_id",
    "selected_slot",
    "health",
    "max_health",
    "resilience",
    "max_resilience",
    "mana",
    "max_mana",
    "exhausted",
    "last_spent_ms",
    "last_resilience_ms",
    "last_combat_ms",
    "mount_uid",
    "rider_uid",
    "following_uid",
    "path",
    "upgrades",
    "inventory_open",
    "creative_menu",
    "hunger",
    "equipment_set",
    "auto_open_doors",
    "hotbar_locked",
    "trinket_slots",
    "total_sets",
    "home_tile_x",
    "home_tile_y",
    "food",
    "damage_per_second",
    "teleport_sequence",
];

fn hit(entry: &mut Entry, v: &mut Value) {
    entry.state["last_hit"] = v["hit"].clone();
    let Some(before) = int(&v["health_before"]) else {
        return;
    };
    entry.state["health"] = before.into();
    let Some(prevented) = v["hit"]["prevented"].as_bool() else {
        return;
    };
    if prevented {
        return;
    }
    let Some(damage) = int(&v["hit"]["damage"]) else {
        return;
    };
    // Mob.isHit spends whole points of resilience first. A subsequent
    // MobHealth update is authoritative, including special death effects.
    let Some(shield) = entry.state["resilience"].as_f64() else {
        return;
    };
    let shield = shield as i32;
    let hp = before
        .saturating_sub(damage.saturating_sub(shield).max(0))
        .max(0);
    v["estimated_health"] = hp.into();
    entry.state["health"] = hp.into();
    entry.state["health_derived"] = true.into();
    entry.state["resilience"] = shield.saturating_sub(damage).max(0).into();
}

fn actor_state(entry: &mut Entry, op: u16, v: &mut Value) {
    for data in [v as &Value, &v["spawn"], &v["fields"]] {
        entry.update(data, ACTOR_STATE);
        if data["movement_id"] == -1 {
            entry.state.as_object_mut().unwrap().remove("path");
        }
        for (flag, key) in [("has_mount", "mount_uid"), ("has_rider", "rider_uid")] {
            if data[flag] == false {
                entry.state[key] = Value::Null;
            }
        }
    }
    if let Some(name) = v["level"]["name"].as_str() {
        entry.state["level"] = name.into();
    }
    if let Some(name) = v["name"]
        .as_str()
        .or_else(|| v["spawn"]["name"].as_str())
        .or_else(|| v["mob"].as_str())
    {
        entry.set_name(name);
    }
    if let Some(id) = v["mob_id"].as_u64().filter(|_| v["mob"].is_null()) {
        entry.set_name(&format!("Mob type {id} #{}", v["spawn"]["mob_uid"]));
    }
    if matches!(
        op,
        Op::PLAYER_RESPAWN
            | Op::MOB_MOUNT
            | Op::SHOW_ATTACK
            | Op::SHOW_ATTACK_ONLY_ITEM
            | Op::SHOW_ITEM_LEVEL_INTERACT
            | Op::SHOW_ITEM_MOB_INTERACT
    ) {
        entry.position(&v["x"], &v["y"], &json!({"x":v["x"],"y":v["y"]}));
    }
    if v["dead"] == false || matches!(op, Op::PLAYER_RESPAWN | Op::SPAWN_PLAYER) {
        entry.state["dead"] = false.into();
        entry.state.as_object_mut().unwrap().remove("respawn_ms");
    }
    if matches!(
        op,
        Op::MOB_HEALTH | Op::MOB_USE_LIFE | Op::SPAWN_MOB | Op::PLAYER_GENERAL | Op::PLAYER_DIE
    ) {
        entry
            .state
            .as_object_mut()
            .unwrap()
            .remove("health_derived");
    }
    if let Some(buffs) = v["effects"]["buffs"]
        .as_array()
        .or_else(|| v["spawn"]["effects"]["buffs"].as_array())
    {
        let mut effects = json!({});
        for effect in buffs {
            effects[effect["buff_id"].to_string()] = effect.clone();
        }
        entry.state["buffs"] = effects;
    }
    match op {
        Op::PLAYER_DIE | Op::DEATH => {
            entry.state["dead"] = true.into();
            entry.state["health"] = 0.into();
        }
        Op::SPAWN_PLAYER => entry.state["spawned"] = true.into(),
        Op::HIT_MOB => hit(entry, v),
        Op::PLAYER_BUFF | Op::MOB_BUFF => {
            if let Some(id) = v["effect"]["buff_id"].as_u64() {
                entry.state["buffs"][id.to_string()] = v["effect"].clone();
            }
        }
        Op::MOB_BUFF_REMOVE => {
            if let Some(buffs) = entry.state["buffs"].as_object_mut() {
                buffs.remove(&v["buff_id"].to_string());
            }
        }
        Op::PLAYER_GENERAL
        | Op::PLAYER_INVENTORY..=Op::PLAYER_INVENTORY_SET_PROXY
        | Op::MOB_INVENTORY
        | Op::MOB_INVENTORY_UPDATE => entry.inventory(op, v),
        _ => {}
    }
}

impl Tracker {
    pub(super) fn related(&mut self, packet: &mut Packet, v: &mut Value, role: &str, wire: &str) {
        let Some(id) = v
            .pointer(&format!("/{wire}"))
            .and_then(int)
            .filter(|id| *id != -1)
        else {
            return;
        };
        // GameUtils.getLevelAttacker resolves a mob first, then a projectile.
        let entry = self.entry(Key::Actor(id)).or_else(|| {
            if role == "attacker" {
                self.entry(Key::Projectile(id))
            } else {
                None
            }
        });
        if let Some(entry) = entry {
            if v["object_id"] == entry.row.id {
                return;
            }
            let mut participant = json!({});
            entry.describe(&mut participant);
            v[role] = participant;
        } else if role == "attacker"
            && let Some(local) = self.reserve_attacker(id)
        {
            v[role] = json!({"object_id":local,"object_name":format!("Attacker #{id}")});
        } else {
            return;
        }
        link(packet, &format!("{role}/"), wire);
    }

    pub(super) fn world_clock(&mut self, v: &mut Value) {
        self.pending_attackers.clear();
        let Some(now) = v["time_ms"].as_i64() else {
            return;
        };
        for entry in self
            .entries
            .values_mut()
            .filter(|e| matches!(e.key, Key::Projectile(_)))
        {
            if entry.expires_at.is_some() {
                continue;
            }
            let data = &entry.state;
            // Vanilla suppresses RemoveProjectile on a wall or range hit.
            // Start the full remaining flight at the first *subsequent*
            // game clock sample, so even fast replay cannot expire it early.
            // Speed is in pixels per 250 ms. Returning and special projectiles
            // get a conservative local inactivity limit of 60 game seconds.
            let lifetime = match (
                data["speed"].as_f64(),
                data["range"].as_f64(),
                data["travelled"].as_f64(),
            ) {
                (Some(speed), Some(range), Some(done))
                    if speed > 0.
                        && range > 0.
                        && !data["projectile"]
                            .as_str()
                            .is_some_and(|s| s.contains("boomerang")) =>
                {
                    ((range - done).max(0.) * 250. / speed).ceil() as i64
                }
                _ => 60_000,
            };
            entry.expires_at = Some(now.saturating_add(lifetime));
        }
        self.leave(v, |e| e.expires_at.is_some_and(|end| now >= end));
    }

    fn actor(&mut self, packet: &mut Packet, op: u16, v: &mut Value) {
        let (wire, uid) = if op == Op::SPAWN_MOB {
            ("spawn/mob_uid", int(&v["spawn"]["mob_uid"]))
        } else if v.get("slot").is_some() {
            ("slot", int(&v["slot"]))
        } else if op == Op::PLAYER_KISSED_PACKET {
            ("from_slot", int(&v["from_slot"]))
        } else {
            ("mob_uid", int(&v["mob_uid"]))
        };
        let Some(uid) = uid else {
            return;
        };
        if wire == "slot" && !(0..i32::from(self.slots)).contains(&uid) {
            return;
        }
        let key = Key::Actor(uid);
        let away = (op == Op::PLAYER_SYNC && v["same_level"] == false)
            || (self
                .hash
                .is_some_and(|hash| v["level"].get("hash").is_some_and(|id| *id != hash)));
        // PlayerDie is followed by Death for the slot's PlayerMob. The
        // connected character still receives syncs before a manual respawn.
        let player_death =
            op == Op::DEATH && v["death"] == true && (0..i32::from(self.slots)).contains(&uid);
        if matches!(op, Op::REMOVE_MOB | Op::DISCONNECT) || op == Op::DEATH && !player_death || away
        {
            let transition = if op == Op::DEATH && v["death"] == true {
                "destroyed"
            } else {
                "left"
            };
            self.retire(key, v, transition);
        } else {
            // A slot can be reused by another character without changing its number.
            if let Some(character) = v["character_id"].as_i64()
                && self.entry(key).is_some_and(|e| {
                    e.state["character_id"]
                        .as_i64()
                        .is_some_and(|old| old != character)
                })
            {
                self.replace(v, key);
            }
            let own = self.own == Some(uid);
            let Some(entry) = self.upsert(key, v) else {
                return;
            };
            let old_name = entry.row.name.clone();
            actor_state(entry, op, v);
            entry.describe(v);
            if old_name != entry.row.name {
                v["identified"] = true.into();
            }
            if own && let Some(center) = region_at(&entry.state["position"]) {
                self.move_window(v, center);
            }
        }
        if v["object_id"].is_u64() {
            link(packet, "", wire);
        }
        for (role, field) in [
            ("attacker", "attacker_uid"),
            ("target", "mob_uid"),
            ("target", "to_slot"),
            ("mount", "mount_uid"),
            ("following", "following_uid"),
            ("rider", "rider_uid"),
        ] {
            self.related(packet, v, role, field);
        }
    }

    fn pickup(&mut self, packet: &mut Packet, op: u16, v: &mut Value) {
        let source = if op == Op::SPAWN_PICKUP_ENTITY {
            "spawn/pickup_uid"
        } else {
            "pickup_uid"
        };
        let Some(uid) = v.pointer(&format!("/{source}")).and_then(int) else {
            return;
        };
        let key = Key::Pickup(uid);
        if op == Op::REMOVE_PICKUP_ENTITY {
            self.retire(key, v, "destroyed");
        } else {
            let Some(entry) = self.upsert(key, v) else {
                return;
            };
            let spawn = &v["spawn"];
            entry.update(v, &["pickup", "pickup_id", "pickup_uid"]);
            entry.update(
                spawn,
                &[
                    "pickup_uid",
                    "stack",
                    "spawn_ms",
                    "cooldown_ms",
                    "height",
                    "target_slot",
                    "target_type",
                ],
            );
            entry.update(&v["target"], &["target_type", "target_slot"]);
            if v["target"]["target_type"] == 0 {
                entry.state["target_slot"] = Value::Null;
            }
            if let Some(name) = spawn["stack"]["item"]
                .as_str()
                .or_else(|| v["item"].as_str())
                .or_else(|| v["pickup"].as_str())
            {
                entry.set_name(name);
                v["identified"] = true.into();
            }
            // A pickup can split a stack. Keep the remaining entity until
            // the authoritative RemovePickupEntity or a refreshed spawn.
            if op == Op::PICKUP_ITEM_ENTITY_PICKUP
                && let (Some(amount), Some(taken)) =
                    (int(&entry.state["stack"]["amount"]), int(&v["amount"]))
            {
                entry.state["stack"]["amount"] = amount.saturating_sub(taken).max(0).into();
                v["remaining_amount"] = entry.state["stack"]["amount"].clone();
            }
            entry.describe(v);
        }
        if v["object_id"].is_u64() {
            link(packet, "", source);
        }
        for wire in ["target_slot", "target/target_slot", "spawn/target_slot"] {
            self.related(packet, v, "player", wire);
        }
    }

    fn projectile(&mut self, packet: &mut Packet, op: u16, v: &mut Value) {
        let wire = if op == Op::SPAWN_PROJECTILE {
            "spawn/projectile_uid"
        } else {
            "projectile_uid"
        };
        let Some(uid) = v.pointer(&format!("/{wire}")).and_then(int) else {
            return;
        };
        let key = Key::Projectile(uid);
        if op == Op::REMOVE_PROJECTILE {
            self.retire(key, v, "destroyed");
        } else {
            let Some(entry) = self.upsert(key, v) else {
                return;
            };
            entry.expires_at = None;
            for source in [v as &Value, &v["spawn"], &v["update"]] {
                entry.update(
                    source,
                    &[
                        "projectile_uid",
                        "projectile",
                        "projectile_id",
                        "attack",
                        "travelled",
                        "speed",
                        "range",
                        "owner_uid",
                    ],
                );
            }
            if let Some(name) = v["projectile"].as_str() {
                entry.set_name(name);
                v["identified"] = true.into();
            }
            entry.describe(v);
        }
        if v["object_id"].is_u64() {
            link(packet, "", wire);
        }
        self.related(packet, v, "target", "mob_uid");
        self.related(packet, v, "owner", "spawn/owner_uid");
    }

    pub(super) fn entities(&mut self, packet: &mut Packet, op: u16, v: &mut Value) {
        match op {
            Op::SPAWN_PICKUP_ENTITY..=Op::PICKUP_ENTITY_TARGET => self.pickup(packet, op, v),
            Op::SPAWN_PROJECTILE..=Op::PROJECTILE_TARGET_UPDATE => self.projectile(packet, op, v),
            Op::LEVEL_EVENT
            | Op::LEVEL_EVENT_ACTION
            | Op::LEVEL_EVENT_OVER
            | Op::FISHING_STATUS => {
                let wire = if op == Op::LEVEL_EVENT {
                    "event_data/event_uid"
                } else {
                    "event_uid"
                };
                if let Some(uid) = v.pointer(&format!("/{wire}")).and_then(int) {
                    let key = Key::Event(uid);
                    if op == Op::LEVEL_EVENT_OVER {
                        self.retire(key, v, "left");
                    } else {
                        let Some(entry) = self.upsert(key, v) else {
                            return;
                        };
                        entry.state["event_uid"] = uid.into();
                        if let Some(name) = v["event"].as_str() {
                            entry.set_name(name);
                        }
                        entry.describe(v);
                    }
                    if v["object_id"].is_u64() {
                        link(packet, "", wire);
                    }
                }
            }
            Op::SETTLEMENT_DATA..=Op::SETTLEMENT_NOTIFICATION_UPDATE => {
                if let Some(uid) = int(&v["settlement_uid"]) {
                    let key = Key::Settlement(uid);
                    if op == Op::REMOVE_SETTLEMENT_DATA {
                        self.retire(key, v, "left");
                    } else {
                        let Some(entry) = self.upsert(key, v) else {
                            return;
                        };
                        entry.update(v, &["settlement_uid", "full", "settlement_bytes"]);
                        entry.describe(v);
                    }
                    if v["object_id"].is_u64() {
                        link(packet, "", "settlement_uid");
                    }
                }
            }
            _ => self.actor(packet, op, v),
        }
    }
}

//! An entity number identifies a snapshot slot. Its role and the meaning of
//! several wire fields depend on the complete state, including inherited values.

use serde_json::{Value, json};
use std::collections::BTreeMap;

use super::{
    BODY_QUEUE, EVENTS, Fields, GameState, MAX_CLIENTS, MODELS, info, items, labels, position,
};

fn number(fields: &Fields, key: &str) -> u64 {
    fields.get(key).and_then(Value::as_u64).unwrap_or_default()
}

fn camera_position(fields: &Fields) -> [f32; 3] {
    ["origin2_x", "origin2_y", "origin2_z"]
        .map(|k| fields.get(k).and_then(Value::as_f64).unwrap_or_default() as f32)
}

fn mirror(fields: &Fields) -> bool {
    // An untargeted misc_portal_surface copies its own origin into origin2.
    position(fields) == camera_position(fields)
}

fn camera_key(fields: &Fields) -> Option<([u32; 3], u64)> {
    let point = match number(fields, "entity_type") {
        6 if !mirror(fields) => camera_position(fields),
        0 if number(fields, "model_index") == 0
            && number(fields, "event_counter") == 0
            && fields.get("event").is_none_or(|v| v == "NONE") =>
        {
            let origin = ["origin_x", "origin_y", "origin_z"]
                .map(|k| fields.get(k).and_then(Value::as_f64).unwrap_or_default() as f32);
            if origin != position(fields) || origin == [0.0; 3] {
                return None;
            }
            origin
        }
        _ => return None,
    };
    Some((point.map(f32::to_bits), number(fields, "client_id")))
}

fn projectile(fields: &Fields) -> (&'static str, &'static str) {
    match fields.get("weapon").and_then(Value::as_str) {
        Some("ROCKET_LAUNCHER") => ("Rocket", "Explodes on impact and deals splash damage."),
        Some("GRENADE_LAUNCHER") => ("Grenade", "Bounces before exploding on a hit or timeout."),
        Some("PLASMA_GUN") => ("Plasma bolt", "Plasma projectile with splash damage."),
        Some("BFG") => ("BFG projectile", "Energy projectile with splash damage."),
        Some("GRAPPLING_HOOK") => ("Grappling hook", "Hook in flight before it attaches."),
        Some("NAILGUN") => ("Nail", "Nailgun projectile that deals direct damage."),
        Some("PROX_LAUNCHER") => ("Proximity mine", "Sticks to a surface or player and arms."),
        _ => ("Missile", "Weapon projectile."),
    }
}

// Temporary ET_EVENTS records and short-lived ET_GENERAL effects share
// the same game event numbers. Unknown events keep their original ID.
fn effect(event: &str) -> Option<&'static str> {
    Some(match event {
        "FOOTSTEP" => "Footstep on a regular surface.",
        "FOOTSTEP_METAL" => "Footstep on metal.",
        "FOOTSPLASH" | "FOOTWADE" => "Footstep in water.",
        "SWIM" => "Swimming stroke.",
        "STEP_4" | "STEP_8" | "STEP_12" | "STEP_16" => "Step height used to smooth the camera.",
        "FALL_SHORT" => "Light landing.",
        "FALL_MEDIUM" | "FALL_FAR" => "Hard landing that can cause fall damage.",
        "JUMP_PAD" => "Player launched by a jump pad.",
        "JUMP" => "Player jumped.",
        "WATER_TOUCH" => "Feet entered water.",
        "WATER_LEAVE" => "Feet left water.",
        "WATER_UNDER" => "Head went underwater.",
        "WATER_CLEAR" => "Head surfaced.",
        "NO_AMMO" => "Weapon ran out of ammunition.",
        "CHANGE_WEAPON" => "Player switched weapons.",
        "FIRE_WEAPON" => "Player fired the current weapon.",
        // ClientEvents handles EV_USE_ITEM0 + the holdable index.
        "USE_ITEM_1" => "Used a personal teleporter.",
        "USE_ITEM_2" => "Used a medkit.",
        "USE_ITEM_3" => "Activated a kamikaze device.",
        "USE_ITEM_4" => "Placed a portal endpoint.",
        "USE_ITEM_5" => "Activated an invulnerability sphere.",
        "OBITUARY" => "Kill report with victim, attacker and cause of death.",
        "SCORE_PLUM" => "Floating score change shown to one player.",
        "GIB_PLAYER" => "The player's body breaks apart.",
        "TELEPORT_OUT" => "Departure effect at the player's previous position.",
        "TELEPORT_IN" => "Arrival effect at a spawn or teleport destination.",
        "ITEM_PICKUP" | "GLOBAL_ITEM_PICKUP" => "Item collected by a player.",
        "ITEM_RESPAWN" => "An item became available again.",
        "ITEM_POP" => "An item vanished from the world.",
        "BULLET_HIT_FLESH" => "Bullet impact on a player.",
        "BULLET_HIT_WALL" => "Bullet impact on a surface.",
        "BULLET" => "Bullet fired by the indicated shooter.",
        "SHOTGUN" => "Shotgun blast with a shared seed for pellet spread.",
        "PAIN" => "Player took damage. The parameter gives remaining health.",
        "DEATH_1" | "DEATH_2" | "DEATH_3" => "Player death sound variant.",
        "POWERUP_QUAD" => "Quad Damage powerup effect.",
        "POWERUP_BATTLE_SUIT" => "Battle Suit protection effect.",
        "POWERUP_REGEN" => "Health regeneration effect.",
        "MISSILE_HIT" => "Projectile impact on a player.",
        "MISSILE_MISS" => "Projectile exploded without a direct player hit.",
        "MISSILE_MISS_METAL" => "Projectile impact on a metal surface.",
        "RAIL_TRAIL" => "Railgun shot trail between its endpoints.",
        "GRENADE_BOUNCE" => "Grenade bounced off a surface.",
        "MINE_STICK" => "Proximity mine attached to a surface.",
        "MINE_TRIGGER" => "Proximity mine triggered before detonation.",
        "GENERAL_SOUND" => "Sound played at an entity's position.",
        "GLOBAL_SOUND" => "Sound played without distance attenuation.",
        "GLOBAL_TEAM_SOUND" => "Team or match announcement.",
        "STOP_LOOP_SOUND" => "Stops a looping sound.",
        "KAMIKAZE" => "Kamikaze explosion and shock wave.",
        "OBELISK_EXPLODE" => "An Overload base was destroyed.",
        "OBELISK_PAIN" => "An Overload base took damage.",
        "INVULNERABILITY_IMPACT" => "Impact on a protective sphere.",
        "JUICED" => "A proximity mine ruptured a protective sphere.",
        "LIGHTNING_BOLT" => "Lightning reflected by a protective sphere.",
        "DEBUG_LINE" => "Debug line drawn between two points.",
        "TAUNT" => "Player taunt.",
        "TAUNT_YES" | "TAUNT_NO" => "Player acknowledgement gesture.",
        "TAUNT_FOLLOW_ME" | "TAUNT_GET_FLAG" | "TAUNT_GUARD_BASE" | "TAUNT_PATROL" => {
            "Player gesture giving a team order."
        }
        _ => return None,
    })
}

impl GameState {
    // locateCamera copies the camera origin and roll into the surface.
    // Resolve only exact, unique pairs once all baselines have arrived.
    pub fn link_cameras(&mut self) {
        self.portal_links.clear();
        let mut pairs = BTreeMap::new();
        for (&id, fields) in self.baselines.range(MAX_CLIENTS..) {
            let Some(key) = camera_key(fields) else {
                continue;
            };
            let (cameras, surfaces) = pairs.entry(key).or_insert_with(|| (Vec::new(), Vec::new()));
            if number(fields, "entity_type") == 6 {
                surfaces.push(id);
            } else {
                cameras.push(id);
            }
        }
        for (cameras, surfaces) in pairs.values() {
            if let ([camera], [surface]) = (&cameras[..], &surfaces[..]) {
                self.portal_links.insert(*camera, *surface);
                self.portal_links.insert(*surface, *camera);
            }
        }
    }

    fn portal_link(&self, id: u16, fields: &Fields) -> Option<u16> {
        let &other = self.portal_links.get(&id)?;
        let original = self.baselines.get(&id)?;
        (number(fields, "entity_type") == number(original, "entity_type")
            && camera_key(fields) == camera_key(original))
        .then_some(other)
    }

    pub fn sound(&self, id: u64) -> Option<&str> {
        // CS_SOUNDS follows the 256 model configstrings. Zero means no sound.
        if !(1..256).contains(&id) {
            return None;
        }
        let sound = self.config(MODELS + 256 + id as u16);
        (!sound.is_empty()).then_some(sound)
    }

    fn speaker_sound(&self, fields: &Fields) -> Option<&str> {
        self.sound(number(fields, "loop_sound"))
            .or_else(|| self.sound(number(fields, "event_parameter")))
    }

    fn objective(&self) -> (&'static str, &'static str) {
        match info(self.config(0), "g_gametype") {
            Some("4" | "5" | "9") => ("flag base", "Base for a capture-the-flag objective."),
            Some("6") => ("obelisk", "Destructible team objective in Overload."),
            Some("7") => (
                "obelisk",
                "Collect skulls and deliver them to the enemy base.",
            ),
            _ => ("objective", "Team objective on the map."),
        }
    }

    pub fn describe(&self, id: u16, fields: &Fields, player: bool) -> (&'static str, String) {
        let n = |key: &str| number(fields, key) as usize;
        let kind_id = if player { 1 } else { n("entity_type") };
        let model = n("model_index");
        if kind_id == 0
            && let Some(portal) = self.portal_link(id, fields)
        {
            return ("Camera", format!("Camera for portal #{portal}"));
        }
        // CopyToBodyQue also copies ET_INVISIBLE after a gib. Spectators
        // and players in intermission can use that type without being dead.
        if matches!(kind_id, 1 | 10)
            && BODY_QUEUE.contains(&id)
            && fields.get("dead") == Some(&Value::Bool(true))
            && n("client_id") < usize::from(MAX_CLIENTS)
        {
            return ("Corpse", self.player_name(n("client_id") as u16));
        }
        if kind_id == 10 && !self.player(id).is_empty() && n("client_id") == usize::from(id) {
            return ("Player", self.player_name(id));
        }
        let kind = match kind_id {
            0 => "General",
            1 => "Player",
            2 => "Item",
            3 => "Missile",
            4 => "Mover",
            5 => "Beam",
            6 => "Portal",
            7 => "Speaker",
            8 => "PushTrigger",
            9 => "TeleportTrigger",
            10 => "Invisible",
            11 => "Grapple",
            12 => "Team",
            _ => "Event",
        };
        let name = match kind_id {
            1 => self.player_name(id),
            2 => items::name(model),
            3 => projectile(fields).0.into(),
            4 | 8 | 9 if model > 0 => self
                .brush(fields)
                .map(|brush| brush.name.clone())
                .unwrap_or_else(|| format!("{kind} *{model}")),
            5 => "Laser beam".into(),
            6 if mirror(fields) => "Mirror".into(),
            6 => "Camera portal".into(),
            7 => self
                .speaker_sound(fields)
                .and_then(|path| path.rsplit('/').next())
                .map_or_else(|| format!("Speaker #{id}"), str::to_owned),
            11 => "Attached grappling hook".into(),
            12 if model <= 2 => format!(
                "{} {}",
                ["Neutral", "Red", "Blue"][model],
                self.objective().0
            ),
            EVENTS.. => labels::event((kind_id - EVENTS) as u32),
            0 if model > 0 && !self.config(MODELS + model as u16).is_empty() => {
                self.config(MODELS + model as u16).to_owned()
            }
            _ => format!("{kind} #{id}"),
        };
        (kind, name)
    }

    pub fn annotate_item(&self, row: &mut Fields, fields: &Fields) {
        let model = number(fields, "model_index") as usize;
        // LaunchItem sets modelindex2 on drops. FinishSpawningItem clears it.
        let dropped = number(fields, "model_index_2") != 0;
        row.insert("dropped".into(), dropped.into());
        let count = if dropped {
            None
        } else {
            self.map_data.item_count(model, fields)
        };
        if let Some((kind, text)) = items::details(model, count, dropped) {
            row.insert("item_type".into(), kind.into());
            row.insert("description".into(), text.into());
            if let Some(count) = count {
                row.insert("map_count".into(), count.into());
            }
        }
    }

    pub fn entity_details(&self, id: u16, fields: &Fields, own: bool) -> Value {
        let (kind, name) = self.describe(id, fields, own);
        let mut row = json!({"entity_id": id, "object_type": kind, "name": name});
        if !own && let Some(brush) = self.brush(fields) {
            row.as_object_mut().unwrap().extend(brush.details.clone());
            return row;
        }
        let hidden = number(fields, "entity_type") == 10;
        let description = match kind {
            "Corpse" => {
                row["client_id"] = number(fields, "client_id").into();
                if hidden {
                    "Hidden body left after respawn."
                } else {
                    "Body left after respawn."
                }
            }
            "Player" if hidden => {
                if fields.get("dead") == Some(&Value::Bool(true)) {
                    "Dead player without a visible body."
                } else if info(self.player(id), "t") == Some("3") {
                    "Spectator without a player model."
                } else if self.config(22) == "1" {
                    "Player hidden during intermission."
                } else {
                    "Player without a visible model."
                }
            }
            "Player" if fields.get("dead") == Some(&Value::Bool(true)) => {
                "Dead player before respawn."
            }
            "Invisible" => "The client draws no model for this entity.",
            "Item" => {
                self.annotate_item(row.as_object_mut().unwrap(), fields);
                return row;
            }
            "Beam" => "Map laser that damages objects along its path.",
            "Portal" if mirror(fields) => "Reflects the scene like a mirror.",
            "Portal" => {
                if let Some(camera) = self.portal_link(id, fields) {
                    row["camera_id"] = camera.into();
                }
                "Displays a remote camera view on a surface."
            }
            "Camera" => {
                row["portal_id"] = self.portal_links[&id].into();
                "Supplies the view shown on a portal surface."
            }
            "Speaker" => {
                if let Some(path) = self.speaker_sound(fields) {
                    row["sound_name"] = path.into();
                }
                if number(fields, "loop_sound") != 0 {
                    "Plays a looping sound."
                } else if number(fields, "client_id") != 0 {
                    "Plays a sound at randomized intervals."
                } else {
                    "Plays a sound when triggered."
                }
            }
            "Missile" | "Grapple" => {
                // OpenArena transmits the shooter for projectile prediction.
                // A map shooter is an entity outside the player slots.
                let owner = number(fields, "other_entity_id") as u16;
                if owner < MAX_CLIENTS
                    && (fields.contains_key("other_entity_id")
                        || self.config(20).starts_with("baseoa")
                        || kind == "Grapple")
                {
                    row["shooter_id"] = owner.into();
                    row["shooter_name"] = self.player_name(owner).into();
                }
                if kind == "Grapple" {
                    "Attached hook pulling its owner toward the anchor."
                } else {
                    projectile(fields).1
                }
            }
            "Team" => {
                let team = number(fields, "model_index");
                if team <= 2 {
                    row["team"] = ["NEUTRAL", "RED", "BLUE"][team as usize].into();
                }
                // Only Overload uses modelindex2 as a 0..255 health fraction.
                if info(self.config(0), "g_gametype") == Some("6")
                    && team != 0
                    && let Some(n) = fields.get("model_index_2").and_then(Value::as_u64)
                {
                    row["health_percent"] = (n as f64 * 100.0 / 255.0).into();
                }
                self.objective().1
            }
            "Mover" => "Map geometry such as a door or lift.",
            "PushTrigger" => "Launches a player with a fixed velocity.",
            "TeleportTrigger" => "Teleports a player on contact.",
            "Event" => {
                let Some(description) = row["name"].as_str().and_then(effect) else {
                    return row;
                };
                description
            }
            "General" => fields
                .get("event")
                .and_then(Value::as_str)
                .and_then(effect)
                .unwrap_or_else(|| {
                    if number(fields, "model_index") == 0 {
                        "General entity without a model."
                    } else {
                        "Model placed in the world by the server."
                    }
                }),
            _ => return row,
        };
        row["description"] = description.into();
        row
    }
}

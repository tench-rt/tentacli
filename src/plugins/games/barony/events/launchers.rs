//! Barony does not attach a launcher UID to an arrow or a falling rock.
//! Combine the initial transform with a short-lived positional sound, then
//! keep one observer row per firing location even after the missile vanishes.
use std::time::Instant;

use serde_json::{Value, json};

use super::{CORRELATION, EventTracker, Kind, MAX_ENTITIES, Sound, f, n};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Site {
    Arrow = 3,
    Boulder = 4,
    Exit = 5,
}

pub(super) fn is_site(id: u64) -> bool {
    matches!(id >> 32, 3..=5)
}

impl Site {
    // Separate namespaces for local pins. Coordinates are map tiles, not UIDs.
    fn key(self, x: u32, y: u32) -> u64 {
        ((self as u64) << 32) | (u64::from(x) << 16) | u64::from(y)
    }

    fn label(self) -> &'static str {
        match self {
            Self::Arrow => "Wall arrow trap",
            Self::Boulder => "Boulder trap",
            Self::Exit => "Exit dungeon floor",
        }
    }

    fn matches(self, editor: u64) -> bool {
        match self {
            Self::Arrow => editor == 32,
            Self::Boulder => matches!(editor, 38 | 102..=105),
            Self::Exit => matches!(editor, 11 | 46),
        }
    }
}

fn ammunition(sprite: u64) -> Option<&'static str> {
    Some(match sprite {
        166 => "Standard",
        924 => "Silver",
        925 => "Piercing",
        926 => "Lightweight",
        927 => "Fire",
        928 => "Knockback",
        929 => "Crystal",
        930 => "Hunting",
        2304 => "Bone",
        2305 => "Black iron",
        _ => return None,
    })
}

fn center(x: f64, y: f64) -> Option<(u32, u32)> {
    // A tile spans 16 world units. Discard ordinary bow sounds away from
    // tile centers and reject fractional or negative coordinates.
    if !(8.0..=65535.).contains(&x)
        || !(8.0..=65535.).contains(&y)
        || x % 16. != 8.
        || y % 16. != 8.
    {
        return None;
    }
    Some((x as u32 / 16, y as u32 / 16))
}

impl EventTracker {
    fn locate_site(&mut self, site: Site, (x, y): (u32, u32)) -> Option<u64> {
        if x > 65535 || y > 65535 {
            return None;
        }
        let local = site.key(x, y);
        if self.objects.contains_key(&local) {
            return Some(local);
        }
        let position = (f64::from(x) * 16. + 8., f64::from(y) * 16. + 8.);
        let mut matched = self.objects.iter().filter(|(_, o)| {
            o.position == Some(position)
                && o.number("editor_sprite").is_some_and(|id| site.matches(id))
        });
        if let Some((&id, _)) = matched.next()
            && matched.next().is_none()
        {
            return Some(id);
        }
        if self.objects.len() >= MAX_ENTITIES {
            return None;
        }
        let object = self.objects.entry(local).or_default();
        object.kind = if site == Site::Exit {
            Kind::Exit
        } else {
            Kind::Trap
        };
        object.position = Some(position);
        object.fields.insert(
            "name".into(),
            format!("{} ({x}, {y}) [inferred]", site.label()).into(),
        );
        object.fields.insert("tile_x".into(), x.into());
        object.fields.insert("tile_y".into(), y.into());
        // A wall launcher is a location. Its model and height are not
        // encoded by the arrow, so only expose the horizontal coordinates.
        Some(local)
    }

    pub(super) fn mark_exit(&mut self, row: &mut Value, x: u64, y: u64) {
        if x > 65535 || y > 65535 {
            return;
        }
        let Some(id) = self.locate_site(Site::Exit, (x as u32, y as u32)) else {
            return;
        };
        if let Some(exit) = self.objects.get_mut(&id) {
            exit.fields.insert("exit_requested".into(), true.into());
            if is_site(id) {
                exit.fields
                    .insert("source".into(), "party_exit_ping".into());
            }
            link(row, id);
        }
    }

    pub(super) fn arrow(&mut self, row: &mut Value, now: Instant) {
        let Some((uid, word)) = n(row, "uid").zip(n(row, "skill_2")) else {
            return;
        };
        // net.cpp reads 12 weapon bits above behavior 17, then a four-bit
        // drop-off adjustment biased by 8. Trap arrows share TOOL_SENTRYBOT
        // (261) with sentry bots. Weapon or sound alone proves nothing.
        if word & 0x800000ff != 0x80000011 {
            return;
        }
        let weapon = (word >> 8) & 0xfff;
        row["arrow_weapon_type"] = weapon.into();
        row["arrow_drop_modifier"] = (((word >> 20) & 15) as i32 - 8).into();
        if let Some(name) = super::item_name(weapon) {
            row["arrow_weapon_name"] = name.into();
        }
        let Some(ammo) = n(row, "sprite").and_then(ammunition) else {
            return;
        };
        row["arrow_type"] = ammo.into();
        if let Some(object) = self.objects.get_mut(&uid) {
            object.copy(
                row,
                &[
                    "arrow_weapon_type",
                    "arrow_weapon_name",
                    "arrow_drop_modifier",
                    "arrow_type",
                ],
            );
        }
        if weapon != 261 {
            return;
        }
        let Some((x, y)) = f(row, "x").zip(f(row, "y")) else {
            return;
        };
        let Some((vx, vy)) = f(row, "vel_x").zip(f(row, "vel_y")) else {
            return;
        };
        // actArrowTrap starts 12 units from the center and moves 7 per
        // 50 Hz tick. The local 150 ms window permits at most 8 ticks.
        let mut origins = self.sounds.iter().filter(|s| {
            matches!(s.sound, 239..=241)
                && now.saturating_duration_since(s.at) <= CORRELATION
                && center(s.x, s.y).is_some()
                && {
                    let (dx, dy) = (x - s.x, y - s.y);
                    let forward = if dy == 0. && vx.abs() == 7. && vy == 0. {
                        dx * vx.signum()
                    } else if dx == 0. && vy.abs() == 7. && vx == 0. {
                        dy * vy.signum()
                    } else {
                        return false;
                    };
                    (12.0..=68.).contains(&forward)
                }
        });
        let Some(&sound) = origins.next() else { return };
        // Each open face plays its own sound. Repeated sounds at the
        // same center form one site, two different centers are ambiguous.
        if origins.any(|s| s.x != sound.x || s.y != sound.y) {
            return;
        }
        self.launch(row, Site::Arrow, sound, Some(ammo));
        self.arrow_plates(sound, now, vx / 7., vy / 7.);
    }

    pub(super) fn launch(&mut self, row: &mut Value, site: Site, sound: Sound, ammo: Option<&str>) {
        let Some(cell) = center(sound.x, sound.y) else {
            return;
        };
        let Some(uid) = n(row, "uid") else { return };
        let Some(id) = self.locate_site(site, cell) else {
            return;
        };
        let Some(trap) = self.objects.get_mut(&id) else {
            return;
        };
        if is_site(id) {
            trap.fields
                .insert("source".into(), "sound_and_projectile".into());
        }
        trap.fields
            .insert("evidence_sound_id".into(), sound.sound.into());
        trap.fields.insert("last_projectile_uid".into(), uid.into());
        let shots = trap.number("observed_projectiles").unwrap_or_default();
        trap.fields
            .insert("observed_projectiles".into(), (shots + 1).into());
        if let Some(ammo) = ammo {
            let mut types: Vec<_> = trap
                .fields
                .get("arrow_types")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            if !types.contains(&ammo) {
                types.push(ammo);
            }
            let name = format!(
                "{} · {} ({}, {}) [inferred]",
                site.label(),
                types.join(" / "),
                cell.0,
                cell.1
            );
            let types = json!(types);
            trap.fields.insert("arrow_types".into(), types);
            trap.fields.insert("name".into(), name.into());
        }
        link(row, id);
        row["launcher"] = site.label().into();
        row["launcher_tile"] = json!({"x":cell.0,"y":cell.1});
        row["evidence_sound_id"] = sound.sound.into();
        if let Some(projectile) = self.objects.get_mut(&uid) {
            projectile.copy(
                row,
                &[
                    "trap_uid",
                    "map_object_id",
                    "landmark_id",
                    "launcher",
                    "launcher_tile",
                    "evidence_sound_id",
                ],
            );
        }
    }
}

fn link(row: &mut Value, id: u64) {
    let field = if is_site(id) {
        "landmark_id"
    } else if super::maps::unlinked(id) {
        "map_object_id"
    } else if row["event"]["type"] == "party.exit_requested" {
        "exit_uid"
    } else {
        "trap_uid"
    };
    row[field] = id.into();
}

#[cfg(test)]
mod tests {
    use super::super::Opcode;
    use super::*;
    use std::time::Duration;

    fn shot(uid: u64, weapon: u32, x: i32, y: i32, vx: i32, vy: i32) -> Value {
        // Arrow marker, neutral drop modifier, hunting quiver model.
        let word = 0x80000011 | (weapon << 8) | (8 << 20);
        json!({"uid":uid,"sprite":930,"skill_2":word,"x":x,"y":y,"z":0,"vel_x":vx,"vel_y":vy})
    }

    fn fire(tr: &mut EventTracker, now: Instant, x: i32, y: i32) {
        tr.observe(
            Opcode::SNDP,
            &mut json!({"sound":240,"volume":96,"x":x,"y":y}),
            now,
        );
    }

    #[test]
    fn four_arrow_directions_are_one_launcher_and_survive_projectile_deletion() {
        let now = Instant::now();
        let mut tr = EventTracker::default();
        tr.observe(
            Opcode::ENTS,
            &mut json!({"uid":4377,"skill":0,"value":1}),
            now,
        );
        for _ in 0..4 {
            fire(&mut tr, now, 136, 520);
        }
        fire(&mut tr, now, 152, 616);
        let id = Site::Arrow.key(8, 32);
        for (uid, x, y, vx, vy) in [
            (4962, 155, 520, 7, 0),
            (4963, 136, 539, 0, 7),
            (4964, 117, 520, -7, 0),
            (4965, 136, 501, 0, -7),
        ] {
            let mut row = shot(uid, 261, x, y, vx, vy);
            tr.observe(Opcode::ENTU, &mut row, now);
            assert_eq!(row["landmark_id"], id);
            assert!(row.get("trap_uid").is_none());
            assert_eq!(row["arrow_drop_modifier"], 0);
            tr.observe(Opcode::ENTD, &mut json!({"uid":uid}), now);
        }
        let mut silver = shot(4966, 261, 152, 597, 0, -7);
        silver["sprite"] = 924.into();
        tr.observe(Opcode::ENTU, &mut silver, now);
        assert_eq!(silver["landmark_id"], Site::Arrow.key(9, 38));
        assert_eq!(silver["arrow_type"], "Silver");
        assert_eq!(tr.objects[&4377].kind, Kind::PressurePlate);
        assert_eq!(tr.objects[&id].fields["observed_projectiles"], 4);
        assert_eq!(tr.objects[&id].fields["arrow_types"], json!(["Hunting"]));
        assert_eq!(tr.objects[&id].kind.group(), "GameObject");
        tr.reset_world();
        assert!(!tr.objects.contains_key(&id));
    }

    #[test]
    fn reject_bow_shots_expired_sounds_and_ambiguous_origins() {
        let now = Instant::now();
        let mut tr = EventTracker::default();
        fire(&mut tr, now, 136, 520);
        for mut arrow in [
            shot(101, 12, 155, 520, 7, 0),
            shot(102, 261, 155, 520, -7, 0),
            shot(103, 261, 155, 522, 7, 0),
        ] {
            tr.observe(Opcode::ENTU, &mut arrow, now);
            assert!(arrow.get("launcher").is_none());
        }
        fire(&mut tr, now, 120, 520);
        let mut arrow = shot(104, 261, 155, 520, 7, 0);
        tr.observe(Opcode::ENTU, &mut arrow, now);
        assert!(arrow.get("launcher").is_none());
        let mut late = shot(105, 261, 155, 520, 7, 0);
        tr.observe(Opcode::ENTU, &mut late, now + Duration::from_millis(151));
        assert!(late.get("launcher").is_none());
        assert!(!tr.objects.keys().any(|id| is_site(*id)));
    }
}

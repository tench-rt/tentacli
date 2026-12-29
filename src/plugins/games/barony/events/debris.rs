//! Identify props that break in one hit without an ENHP health bar.
//! Each stage must describe the same reliable host sequence.
use std::time::Instant;

use serde_json::{Value, json};

use super::{CORRELATION, EventTracker, Kind, LOCAL, Opcode, f, n};

pub(super) struct Debris {
    uid: u64,
    sprite: u64,
    next: u32,
    at: Instant,
    impact: Option<(u64, f64, f64)>,
    loot: Vec<u64>,
}

impl EventTracker {
    pub(super) fn track_debris(
        &mut self,
        op: &str,
        row: &mut Value,
        now: Instant,
        sequence: Option<u32>,
    ) {
        let Some(seq) = sequence else { return };
        if op == Opcode::SPPE && n(row, "particle_type") == Some(1) {
            // PARTICLE_EFFECT_ABILITY_ROCK can be a spell as well. Wait
            // for the break sound and the deletion of the original UID.
            self.debris = n(row, "uid")
                .zip(n(row, "particle_sprite"))
                .map(|(uid, sprite)| Debris {
                    uid,
                    sprite,
                    at: now,
                    next: seq.wrapping_add(1),
                    impact: None,
                    loot: Vec::new(),
                });
            return;
        }
        let Some(mut pending) = self.debris.take() else {
            return;
        };
        if seq != pending.next || now.saturating_duration_since(pending.at) > CORRELATION {
            return;
        }
        pending.next = seq.wrapping_add(1);
        match op {
            Opcode::SNDP if pending.impact.is_none() && n(row, "volume") == Some(128) => {
                if let Some((sound, (x, y))) = n(row, "sound").zip(f(row, "x").zip(f(row, "y"))) {
                    pending.impact = Some((sound, x, y));
                    self.debris = Some(pending);
                }
            }
            // BREK carries the released item or gold UID, never the prop.
            // Cap the local evidence list independently of packet lengths.
            Opcode::BREK if pending.impact.is_some() && pending.loot.len() < 64 => {
                if let Some(id) =
                    n(row, "uid").filter(|&id| id != pending.uid && id > 0 && id <= i32::MAX as u64)
                {
                    pending.loot.push(id);
                    self.debris = Some(pending);
                }
            }
            Opcode::ENTD if n(row, "uid") == Some(pending.uid) => self.shatter(row, pending),
            _ => {}
        }
    }

    fn shatter(&mut self, row: &mut Value, pending: Debris) {
        let Some((sound, x, y)) = pending.impact else {
            return;
        };
        let Some((names, model)) = LOCAL.breakables.shattered(pending.sprite, sound) else {
            return;
        };
        let Some(object) = self.entity_mut(pending.uid) else {
            return;
        };
        if !matches!(
            object.kind,
            Kind::Unknown | Kind::Decoration | Kind::Breakable
        ) {
            return;
        }
        object.kind = Kind::Breakable;
        if object.position.is_none() {
            object.position = Some((x, y));
        }
        if object.text("name").is_none() {
            if let [name] = names.as_slice() {
                object.fields.insert("name".into(), (*name).into());
            } else {
                row["possible_types"] = json!(names);
                object.fields.insert(
                    "name".into(),
                    if pending.sprite == 187 {
                        "Wooden prop"
                    } else {
                        "Breakable"
                    }
                    .into(),
                );
            }
            row["name_source"] = "fragments_and_sound".into();
        }
        if object.sprite.is_none() && model.is_some() {
            object.sprite = model;
            object.update_model(&LOCAL);
            row["model_source"] = "fragments_and_sound".into();
        }
        row["fragment_sprite"] = pending.sprite.into();
        row["evidence_sound_id"] = sound.into();
        row["released_uids"] = json!(pending.loot);
        row["event"]["confidence"] = "inferred".into();
        row["event"]["type"] = "breakable.destroyed".into();
        row["event"]["description"] = "Breakable destroyed".into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn observed(tr: &mut EventTracker, now: Instant, seq: u32, op: &str, fields: Value) -> Value {
        let mut message = json!({"sender":0,"sequence":seq,"packet":fields});
        tr.observe(op, &mut message, now);
        message["packet"].take()
    }

    #[test]
    fn one_hit_sarcophagus_releases_loot_but_keeps_its_own_uid() {
        let mut tr = EventTracker::default();
        let now = Instant::now();
        observed(
            &mut tr,
            now,
            1,
            Opcode::SPPE,
            json!({"uid":8595,"particle_type":1,"particle_sprite":1340}),
        );
        observed(
            &mut tr,
            now,
            2,
            Opcode::SNDP,
            json!({"sound":67,"volume":128,"x":712,"y":476}),
        );
        observed(&mut tr, now, 3, Opcode::BREK, json!({"uid":8576}));
        let gone = observed(&mut tr, now, 4, Opcode::ENTD, json!({"uid":8595}));
        assert_eq!(gone["object_name"], "sarcophagus");
        assert_eq!(gone["event"]["type"], "breakable.destroyed");
        assert_eq!(gone["event"]["position"]["x"], 712.);
        assert_eq!(gone["released_uids"], json!([8576]));
        assert_eq!(tr.objects[&8576].kind, Kind::Loot);
        assert!(!tr.objects.contains_key(&8595));
    }

    #[test]
    fn never_guess_a_destroyed_prop_from_a_spell_or_an_unrelated_removal() {
        for (uid, sfx, gap, elapsed) in
            [(7, 67, 0, 0), (6, 68, 0, 0), (6, 67, 1, 0), (6, 67, 0, 151)]
        {
            let mut tr = EventTracker::default();
            let now = Instant::now();
            observed(
                &mut tr,
                now,
                1,
                Opcode::SPPE,
                json!({"uid":6,"particle_type":1,"particle_sprite":1340}),
            );
            observed(
                &mut tr,
                now,
                2 + gap,
                Opcode::SNDP,
                json!({"sound":sfx,"volume":128,"x":64,"y":80}),
            );
            let gone = observed(
                &mut tr,
                now + Duration::from_millis(elapsed),
                3 + gap,
                Opcode::ENTD,
                json!({"uid":uid}),
            );
            assert_ne!(gone["event"]["type"], "breakable.destroyed");
            assert!(gone.get("object_name").is_none());
        }
    }
}

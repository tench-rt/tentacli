//! Pair positional sounds with state updates in either arrival order.
//! These are observations, never commands or authoritative snapshots.
use std::time::Instant;

use serde_json::{Value, json};

use super::{
    CORRELATION, EventTracker, Kind, MAX_SOUNDS, Sound, add_position, f, i, n, sound_kind,
    state_event,
};

pub(super) struct LidUpdate {
    uid: u64,
    open: bool,
    at: Instant,
}

impl EventTracker {
    pub(super) fn track_sound(&mut self, v: &mut Value, now: Instant, sequence: Option<u32>) {
        let Some((id, volume)) = n(v, "sound").zip(n(v, "volume")) else {
            return;
        };
        let Some((kind, open, _)) = sound_kind(id, volume) else {
            return;
        };
        let emitter = n(v, "uid");
        let Some((x, y)) = f(v, "x")
            .zip(f(v, "y"))
            .or_else(|| self.objects.get(&emitter?)?.position)
        else {
            return;
        };
        let sound = Sound {
            kind,
            open,
            emitter,
            x,
            y,
            at: now,
            sound: id,
            sequence,
        };
        if kind == Kind::ChestLid && self.match_lid(v, sound) {
            return;
        }
        if self.sounds.len() >= MAX_SOUNDS {
            self.sounds.pop_front();
        }
        self.sounds.push_back(sound);
    }

    // actchest.cpp sends ENTS for skill[1] before playing sound 21/22.
    // Never edit a previous packet or match two possible lids to one sound.
    fn match_lid(&mut self, row: &mut Value, sound: Sound) -> bool {
        self.pending_lids
            .retain(|p| sound.at.saturating_duration_since(p.at) <= CORRELATION);
        let mut candidates = self.pending_lids.iter().enumerate().filter(|(_, pending)| {
            Some(pending.open) == sound.open
                && sound.emitter.is_none_or(|id| id == pending.uid)
                && self.objects.get(&pending.uid).is_some_and(|o| {
                    matches!(o.kind, Kind::Unknown | Kind::ChestLid)
                        && o.position
                            .is_none_or(|(x, y)| (x - sound.x).hypot(y - sound.y) < 16.0)
                })
        });
        let Some((index, _)) = candidates.next() else {
            return false;
        };
        if candidates.next().is_some() {
            return false;
        }
        let Some(update) = self.pending_lids.remove(index) else {
            return false;
        };
        let Some(object) = self.objects.get_mut(&update.uid) else {
            return false;
        };
        if object.kind == Kind::ChestLid {
            // ENTS already described this transition using the known UID.
            return true;
        }
        object.kind = Kind::ChestLid;
        object.position = Some((sound.x, sound.y));
        object
            .fields
            .insert("evidence_sound_id".into(), sound.sound.into());
        if let Some(mut event) = state_event(
            object.kind,
            update.uid,
            1,
            i64::from(update.open),
            "inferred",
        ) {
            object.fields.insert("state".into(), event["state"].clone());
            event["evidence_sound_id"] = sound.sound.into();
            add_position(&mut event, object);
            row["event"] = event;
        }
        true
    }

    // Sound 28 is the impact location on many different targets. Use only
    // adjacent reliable messages and never turn its X/Y into an actor UID.
    pub(super) fn impact(&mut self, row: &mut Value, sequence: Option<u32>) {
        let Some(seq) = sequence else { return };
        if let Some(sound) = self.sounds.iter().find(|s| {
            s.sound == 28
                && s.sequence == Some(seq.wrapping_sub(1))
                && s.emitter.is_none_or(|uid| Some(uid) == n(row, "uid"))
        }) {
            row["impact"] =
                json!({"x":sound.x,"y":sound.y,"source":"SNDP","confidence":"inferred"});
        }
    }

    pub(super) fn track_summon(&mut self, row: &Value) {
        // actfountain.cpp can summon a succubus or incubus on the fountain
        // or a neighboring tile. Drinking (52) alone also occurs with potions.
        if !matches!(n(row, "monster_type"), Some(15 | 24)) {
            return;
        }
        let Some((x, y)) = f(row, "x").zip(f(row, "y")) else {
            return;
        };
        let mut drinks = self
            .sounds
            .iter_mut()
            .filter(|s| s.sound == 52 && (s.x - x).hypot(s.y - y) < 32.0);
        if let Some(sound) = drinks.next()
            && drinks.next().is_none()
        {
            sound.kind = Kind::Fountain;
        }
    }

    pub(super) fn track_skill(&mut self, v: &mut Value, now: Instant, sequence: Option<u32>) {
        let Some((uid, (skill, val))) = n(v, "uid").zip(n(v, "skill").zip(i(v, "value"))) else {
            return;
        };
        if self.removed.contains(&uid) {
            return;
        }
        self.match_marker(uid, skill, val);
        self.spear_signal(uid, skill, val, sequence, now);
        if skill == 6
            && (1..=i32::MAX as i64).contains(&val)
            && let Some(slot) = self.avatars.iter().position(|&id| id == Some(val as u64))
            && let Some(object) = self.entity_mut(uid)
            && matches!(
                object.kind,
                Kind::Unknown | Kind::Station | Kind::Cauldron | Kind::Workbench | Kind::Mailbox
            )
        {
            // ENTS identifies the station, skill[6] holds its user's entity
            // UID. Direct CAUO/WRKO/MBXO go to that client alone.
            if object.kind == Kind::Unknown {
                object.kind = Kind::Station;
                object.fields.insert(
                    "possible_types".into(),
                    json!(["Cauldron", "Workbench", "Mailbox"]),
                );
            }
            self.map.station_users[slot] = Some((uid, now));
            v["interacting_uid"] = val.into();
            v["player"] = slot.into();
            if let Some(name) = &self.names[slot] {
                v["player_name"] = name.as_str().into();
            }
        }
        // actPedestalOrb broadcasts occupancy and expected colour in
        // consecutive skill[0] and [1] updates when the chamber loads.
        if skill == 1
            && self.map.pedestal_hints.get(&uid) == Some(&(val as u64))
            && let Some(object) = self.objects.get_mut(&uid)
            && object.kind == Kind::Unknown
            && object.fields.get("skills").and_then(|v| n(v, "0")) == Some(val as u64)
        {
            object.orb_pedestal(val as u64);
            object
                .fields
                .insert("source".into(), "orb_chamber_and_state".into());
            object
                .fields
                .insert("model_source".into(), "local_map".into());
            object.fields.insert("occupied".into(), true.into());
            object.update_model(&super::LOCAL);
        }
        if skill == 0
            && self
                .objects
                .get(&uid)
                .is_some_and(|o| o.kind == Kind::AssistShrine)
            && (1..=i32::MAX as i64).contains(&val)
        {
            v["interacting_uid"] = val.into();
            if let Some(slot) = self.avatars.iter().position(|v| *v == Some(val as u64)) {
                v["player"] = slot.into();
                if let Some(name) = &self.names[slot] {
                    v["player_name"] = name.as_str().into();
                }
            }
        }
        if skill == 0
            && val == 1
            && self
                .objects
                .get(&uid)
                .is_none_or(|o| o.kind == Kind::Unknown)
        {
            self.plate_signal(uid, now);
        }
        if skill == 0 && val == 0 && !self.objects.contains_key(&uid) {
            // A potion also uses sound 52. Accept only the immediately
            // following reliable depletion, or the fountain spell sequence
            // 52, 168, MAGE, ENTS. The sound locates the drinker, not the well.
            for sound in self.sounds.iter_mut().filter(|s| s.sound == 52) {
                if let Some(delta) = sound.sequence.zip(sequence).map(|(a, b)| b.wrapping_sub(a))
                    && (delta == 1
                        || delta == 3
                            && self.map.fountain_effect == sequence.map(|s| s.wrapping_sub(1)))
                {
                    sound.kind = Kind::Fountain;
                }
            }
        }
        // A follower slot can arrive before the first full monster transform.
        if skill == 42
            && (0..super::LOBBY_SLOTS as i64).contains(&val)
            && let Some(object) = self.entity_mut(uid)
            && object.kind == Kind::Unknown
        {
            object.kind = Kind::Monster;
            object.confirmed = true;
        }
        if skill == 7
            && self
                .objects
                .get(&uid)
                .is_some_and(|o| o.kind == Kind::DaedalusShrine)
        {
            v["cooldown_seconds"] = (val as f64 / 50.).into();
        }
        let known = self.objects.get(&uid);
        let candidates: Vec<_> = self
            .sounds
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                let compatible = match s.kind {
                    Kind::Door => skill == 3 && (0..=2).contains(&val),
                    Kind::Gate => skill == 3 && val == 1,
                    Kind::ChestLid => skill == 1 && (0..=1).contains(&val),
                    Kind::Lever => skill == 0 && (0..=1).contains(&val),
                    Kind::Sink | Kind::Fountain => skill == 0 && val == 0,
                    Kind::Unknown if s.sound == 82 => skill == 3 && val == 0,
                    _ => false,
                };
                compatible
                    && s.emitter.is_none_or(|id| id == uid)
                    && s.open.is_none_or(|o| o == (val != 0))
                    && known.is_none_or(|object| {
                        // One tile spans 16 world units.
                        (object.kind == s.kind || object.kind == Kind::Unknown)
                            && object
                                .position
                                .is_none_or(|(x, y)| (x - s.x).hypot(y - s.y) < 16.0)
                    })
            })
            .map(|(j, _)| j)
            .collect();
        let mut sound_id = None;
        // Multiple matching sounds cannot identify a unique source.
        if let [index] = candidates.as_slice()
            && let Some(s) = self.sounds.remove(*index)
        {
            sound_id = Some(s.sound);
            let gate = s.sound == 82 && self.map.gates.contains(&(s.x as u32, s.y as u32));
            if known
                .is_none_or(|object| !object.confirmed && !object.fields.contains_key("map_file"))
                && let Some(object) = self.entity_mut(uid)
            {
                object.kind = if gate { Kind::Gate } else { s.kind };
                object
                    .fields
                    .insert("evidence_sound_id".into(), s.sound.into());
                if s.sound == 82 && !gate {
                    // Both a closing gate and a retracting spear trap use this pair.
                    object
                        .fields
                        .insert("possible_types".into(), json!(["Gate", "SpearTrap"]));
                } else {
                    if s.kind != Kind::Fountain {
                        object.position = Some((s.x, s.y));
                    }
                    object.resolve_fixture_model();
                }
            }
        } else if candidates.is_empty()
            && skill == 0
            && val == 1
            && known.is_none()
            && self.generated_trap_range(uid)
            && let Some(plate) = self.entity_mut(uid)
        {
            super::traps::mark_generated_plate(plate);
        } else if candidates.is_empty()
            && skill == 3
            && val == 0
            && !self.objects.contains_key(&uid)
            && self.possible_campfire(uid)
            && let Some(object) = self.entity_mut(uid)
        {
            object.kind = Kind::Campfire;
            object.sprite = Some(162);
            object
                .fields
                .insert("name".into(), "Campfire [inferred]".into());
            object
                .fields
                .insert("source".into(), "generated_population_and_state".into());
            object
                .fields
                .insert("model_source".into(), "inferred".into());
            object.update_model(&super::LOCAL);
        } else if candidates.is_empty()
            && skill == 1
            && (0..=1).contains(&val)
            && self
                .objects
                .get(&uid)
                .is_none_or(|o| matches!(o.kind, Kind::Unknown | Kind::ChestLid))
        {
            if self.pending_lids.len() == MAX_SOUNDS {
                self.pending_lids.pop_front();
            }
            self.pending_lids.push_back(LidUpdate {
                uid,
                open: val == 1,
                at: now,
            });
        }
        if let Some(o) = self.objects.get(&uid)
            && let Some(mut e) = state_event(
                o.kind,
                uid,
                skill,
                val,
                if o.confirmed { "confirmed" } else { "inferred" },
            )
        {
            add_position(&mut e, o);
            if let Some(id) = n(v, "interacting_uid") {
                e["actor_uid"] = id.into();
                e["actor_slot"] = v["player"].clone();
            }
            if let Some(id) = sound_id {
                e["evidence_sound_id"] = json!(id);
            }
            if o.fields
                .get("skills")
                .and_then(|values| i(values, &skill.to_string()))
                == Some(val)
            {
                e["state_unchanged"] = json!(true);
            }
            if o.kind == Kind::Lever && skill == 0 && e["state_unchanged"] != true {
                self.last_switch = Some((uid, now));
            }
            if o.kind == Kind::Gate
                && skill == 3
                && let Some((other, t)) = self
                    .last_switch
                    .filter(|(_, t)| now.saturating_duration_since(*t) <= CORRELATION)
            {
                e["possible_trigger_uid"] = json!(other);
                e["causality_confidence"] = json!("inferred");
                e["trigger_delay_ms"] = json!(now.saturating_duration_since(t).as_millis() as u64);
            }
            v["event"] = e;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::games::barony::opcodes::Opcode;
    use std::time::Duration;

    #[test]
    fn late_sound_must_match_one_live_lid_within_the_window() {
        let start = Instant::now();
        for (ids, delay, matched) in [
            (&[91][..], Duration::from_millis(1), true),
            (&[91, 92][..], Duration::ZERO, false),
            (&[91][..], CORRELATION + Duration::from_millis(1), false),
        ] {
            let mut tracker = EventTracker::default();
            for uid in ids {
                tracker.observe(
                    Opcode::ENTS,
                    &mut json!({"uid":uid,"skill":1,"value":1}),
                    start,
                );
            }
            // Chest sound 21 has volume 64. Doors use the same sound at 96.
            let mut sound = json!({"x":264,"y":213,"sound":21,"volume":64});
            assert_eq!(
                tracker.observe(Opcode::SNDP, &mut sound, start + delay),
                matched
            );
            let lid = &tracker.objects[&91];
            if matched {
                assert_eq!(lid.kind, Kind::ChestLid);
                assert_eq!(lid.text("state"), Some("open"));
                assert_eq!(sound["event"]["object_uid"], 91);
                assert_eq!(sound["event"]["confidence"], "inferred");
                assert!(sound.get("uid").is_none());
            } else {
                assert_eq!(lid.kind, Kind::Unknown);
            }
        }
    }

    #[test]
    fn drinking_needs_a_nearby_summon_and_a_depletion_update() {
        let now = Instant::now();
        for (monster, expected) in [(15, Kind::Fountain), (4, Kind::Unknown)] {
            let mut tracker = EventTracker::default();
            let mut drink = json!({"x":446,"y":185,"sound":52,"volume":64});
            tracker.observe(Opcode::SNDP, &mut drink, now);
            let mut summon = json!({"uid":819,"x":456,"y":184,"monster_type":monster});
            tracker.observe(Opcode::SUMM, &mut summon, now);
            let mut state = json!({"uid":316,"skill":0,"value":0});
            tracker.observe(Opcode::ENTS, &mut state, now);
            assert_eq!(tracker.objects[&316].kind, expected);
            assert!(tracker.objects[&316].position.is_none());
        }
    }

    #[test]
    fn shared_sound_does_not_invent_a_gate_or_spear_trap() {
        let now = Instant::now();
        let mut tracker = EventTracker::default();
        let mut sound = json!({"x":456,"y":424,"sound":82,"volume":64});
        tracker.observe(Opcode::SNDP, &mut sound, now);
        let mut state = json!({"uid":534,"skill":3,"value":0});
        tracker.observe(Opcode::ENTS, &mut state, now);
        let object = &tracker.objects[&534];
        assert_eq!(object.kind, Kind::Unknown);
        assert_eq!(
            object.fields["possible_types"],
            json!(["Gate", "SpearTrap"])
        );
        let mut update = json!({"uid":534,"x":456,"y":424,"sprite":186});
        tracker.observe(Opcode::ENTU, &mut update, now);
        assert_eq!(tracker.objects[&534].kind, Kind::Gate);
        assert!(!tracker.objects[&534].fields.contains_key("possible_types"));
    }
}

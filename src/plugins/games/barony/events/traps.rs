//! Generated boulder lanes are appended after the room records. The
//! pressure plates are invisible and normally get only ENTS, never ENTU.
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{CORRELATION, EventTracker, Kind, MAX_SOUNDS, Sound, f, launchers::Site, n};

#[derive(Default)]
pub(super) struct TrapHints {
    recent: VecDeque<(u64, Instant)>,
    spear: Option<(u64, u32, Sound)>,
    lanes: Vec<Lane>,
    arrow_paths: HashSet<(u32, u32)>,
    unlinked: HashMap<(u32, u32), Option<u64>>,
}

// A partial generator log identifies a plate's tile but not its UID.
// Multiple markers on a single tile cannot be distinguished by contact.
fn tile((x, y): (f64, f64)) -> (u32, u32) {
    ((x / 16.) as u32, (y / 16.) as u32)
}

impl TrapHints {
    pub fn unlink_plate(&mut self, id: u64) {
        self.unlinked.retain(|_, key| *key != Some(id));
    }

    pub fn record_plate(&mut self, id: u64, point: (f64, f64)) {
        self.unlinked
            .entry(tile(point))
            .and_modify(|v| *v = None)
            .or_insert(Some(id));
    }
}

#[derive(Clone, Copy)]
struct Lane {
    first: u64,
    last: u64,
    anchored: bool,
    released_at: Instant,
    origin: (f64, f64),
    step: (f64, f64),
    boulder: u64,
}

// The generated trap wires up to ten tiles. A circuit node follows
// each plate, so the first and last plate IDs differ by at most 18.
const MAX_SPAN: u64 = 18;

// A trap plays its firing sound during the same power transition.
// Allow two 50 Hz ticks locally for scheduling and packet reordering.
const SWITCH_DELAY: Duration = Duration::from_millis(40);

fn unidentified_signal(o: &super::Object) -> bool {
    (o.kind == Kind::Unknown || o.text("source") == Some("generated_trap_range"))
        && o.sprite.is_none()
        && o.fields.get("skills").and_then(|v| n(v, "0")) == Some(1)
}

pub(super) fn mark_generated_plate(plate: &mut super::Object) {
    plate.kind = Kind::PressurePlate;
    plate
        .fields
        .insert("name".into(), "Pressure plate [inferred]".into());
    plate
        .fields
        .insert("source".into(), "generated_trap_range".into());
}

fn difference(a: Instant, b: Instant) -> Duration {
    a.max(b).duration_since(a.min(b))
}

impl Lane {
    fn accepts(&self, uid: u64, now: Instant) -> bool {
        // The first impact can follow the rock's ENTU rather than precede
        // it. Only move the lower boundary during this release.
        let late_first = !self.anchored
            && uid < self.first
            && self.last - uid <= MAX_SPAN
            && now.saturating_duration_since(self.released_at) <= SWITCH_DELAY;
        uid < self.boulder
            && uid.abs_diff(self.first).is_multiple_of(2)
            && (late_first
                || (self.first..=self.last + 2).contains(&uid) && uid - self.first <= MAX_SPAN)
    }
}

impl EventTracker {
    // A pressure plate may activate before any generated monster
    // arrives. Revisit only the bounded list of recent ENTS signals,
    // respecting any position or identity learned in the meantime.
    pub(super) fn resolve_early_plates(&mut self, now: Instant) {
        let recent: Vec<_> = self
            .map
            .traps
            .recent
            .iter()
            .filter_map(|&(id, at)| {
                (now.saturating_duration_since(at) <= Duration::from_millis(500)
                    && self.generated_trap_range(id))
                .then_some(id)
            })
            .collect();
        for id in recent {
            if let Some(plate) = self
                .objects
                .get_mut(&id)
                .filter(|o| o.kind == Kind::Unknown && unidentified_signal(o))
            {
                mark_generated_plate(plate);
                plate.fields.insert("state".into(), "on".into());
            }
        }
    }

    pub(super) fn spear_signal(
        &mut self,
        uid: u64,
        skill: u64,
        val: i64,
        sequence: Option<u32>,
        now: Instant,
    ) {
        let Some(seq) = sequence else { return };
        if skill == 3 && (0..=1).contains(&val) {
            // Gate and spear sounds overlap. actSpearTrap follows the
            // status with skill[4] (extension time, in 50 Hz ticks).
            self.map.traps.spear = self
                .sounds
                .iter()
                .find(|s| {
                    s.sound == 82
                        && s.sequence == Some(seq.wrapping_sub(1))
                        && s.emitter.is_none_or(|id| id == uid)
                })
                .map(|&s| (uid, seq.wrapping_add(1), s));
            return;
        }
        if skill != 4 || !(0..=61).contains(&val) {
            return;
        }
        let Some((id, next, sound)) = self.map.traps.spear.take() else {
            return;
        };
        if id != uid || seq != next || now.saturating_duration_since(sound.at) > CORRELATION {
            return;
        }
        let Some(trap) = self.objects.get_mut(&uid) else {
            return;
        };
        if !matches!(trap.kind, Kind::Unknown | Kind::SpearTrap) {
            return;
        }
        trap.kind = Kind::SpearTrap;
        trap.position = Some((sound.x, sound.y));
        trap.fields.remove("possible_types");
        trap.fields.insert("evidence_sound_id".into(), 82.into());
        trap.fields
            .insert("source".into(), "spear_sound_and_timer".into());
        trap.fields.insert("extension_ticks".into(), val.into());
        trap.fields
            .entry("name")
            .or_insert_with(|| "Spear trap [inferred]".into());
        trap.resolve_fixture_model();
        // maps.cpp appends a pressure plate to a generated spear trap.
        // Do not synthesize the adjacent UID. It must have fired as well.
        let plate_uid = uid + 1;
        if self
            .map
            .traps
            .recent
            .iter()
            .any(|&(id, t)| id == plate_uid && difference(t, sound.at) <= CORRELATION)
            && let Some(plate) = self
                .objects
                .get_mut(&plate_uid)
                .filter(|o| unidentified_signal(o))
        {
            plate.kind = Kind::PressurePlate;
            plate.position = Some((sound.x, sound.y));
            plate
                .fields
                .insert("name".into(), "Spear trap pressure plate [inferred]".into());
            plate
                .fields
                .insert("source".into(), "spear_and_plate".into());
            plate.fields.insert("trap_uid".into(), uid.into());
            plate.fields.insert("state".into(), "on".into());
            plate.fields.insert("z".into(), 0.into());
        }
    }

    pub(super) fn plate_signal(&mut self, uid: u64, now: Instant) {
        if self.map.after_rooms.is_some_and(|first| uid <= first) {
            return;
        }
        let hints = &mut self.map.traps;
        hints
            .recent
            .retain(|(_, t)| now.saturating_duration_since(*t) <= CORRELATION);
        if hints.recent.len() >= MAX_SOUNDS {
            hints.recent.pop_front();
        }
        hints.recent.push_back((uid, now));
        // Signals need not arrive in UID order. A character can step on a
        // distant plate before the falling boulder triggers the first one.
        if let Some(lane) = hints.lanes.iter_mut().rev().find(|r| r.accepts(uid, now)) {
            lane.first = lane.first.min(uid);
            lane.last = lane.last.max(uid);
            // A second actor can touch the far end before the boulder
            // gets there. Extend only through observed, contiguous signals.
            while lane.last - lane.first < MAX_SPAN
                && lane.last + 2 < lane.boulder
                && self
                    .objects
                    .get(&(lane.last + 2))
                    .is_some_and(unidentified_signal)
            {
                lane.last += 2;
            }
            let became_anchored = !lane.anchored && lane.last - lane.first == MAX_SPAN;
            lane.anchored |= became_anchored;
            let lane = *lane;
            // Never create UIDs for plates we did not actually see.
            for id in (lane.first..=lane.last).step_by(2) {
                if id == uid
                    || self.objects.get(&id).is_some_and(|o| {
                        unidentified_signal(o)
                            || became_anchored && o.number("boulder_uid") == Some(lane.boulder)
                    })
                {
                    self.mark_plate(id, lane);
                }
            }
        }
    }

    pub(super) fn arrow_plates(&mut self, sound: Sound, now: Instant, dx: f64, dy: f64) {
        let hints = &mut self.map.traps;
        // A generated plate can be retriggered while the trap is reloading.
        // Keep only the first ten cells of a verified firing direction.
        if hints.arrow_paths.len() < MAX_SOUNDS * 10 {
            for step in 1..=10 {
                let x = sound.x + dx * 16. * f64::from(step);
                let y = sound.y + dy * 16. * f64::from(step);
                if x < 0. || y < 0. {
                    break;
                }
                hints.arrow_paths.insert(tile((x, y)));
            }
        }
        let count = self
            .sounds
            .iter()
            .filter(|s| {
                matches!(s.sound, 239..=241)
                    && s.x == sound.x
                    && s.y == sound.y
                    && difference(s.at, sound.at) <= SWITCH_DELAY
            })
            .count();
        let mut ids: Vec<_> = hints
            .recent
            .iter()
            .filter_map(|&(id, t)| {
                (now.saturating_duration_since(t) <= CORRELATION
                    && difference(t, sound.at) <= SWITCH_DELAY
                    && self.objects.get(&id).is_some_and(unidentified_signal))
                .then_some(id)
            })
            .collect();
        ids.sort_unstable();
        ids.dedup();
        if ids.len() > count {
            return;
        }
        for id in ids {
            let Some(object) = self.objects.get_mut(&id) else {
                continue;
            };
            object.kind = Kind::PressurePlate;
            object
                .fields
                .insert("name".into(), "Arrow trap pressure plate [inferred]".into());
            object
                .fields
                .insert("source".into(), "arrow_release".into());
            object.fields.insert("state".into(), "on".into());
            object
                .fields
                .insert("evidence_sound_id".into(), sound.sound.into());
        }
    }

    pub(super) fn plate_contact(&mut self, row: &mut Value, now: Instant) {
        let hints = &self.map.traps;
        if hints
            .recent
            .back()
            .is_none_or(|&(_, at)| now.saturating_duration_since(at) > CORRELATION)
        {
            return;
        }
        let Some(actor) = n(row, "uid") else { return };
        let Some(object) = self.objects.get(&actor) else {
            return;
        };
        if !matches!(object.kind, Kind::Player | Kind::Monster | Kind::Vendor) {
            return;
        }
        let Some(cell) = object.position.map(tile) else {
            return;
        };
        let key = hints.unlinked.get(&cell).copied().flatten();
        if key.is_none() && !(row["moved"] == true && hints.arrow_paths.contains(&cell)) {
            return;
        }
        // A silent ENTS skill[0]=1 is also used by other mechanisms.
        // Require one candidate and an actual actor on this plate's tile.
        let mut candidates = hints.recent.iter().filter_map(|&(id, t)| {
            (now.saturating_duration_since(t) <= CORRELATION
                && self.objects.get(&id).is_some_and(|o| {
                    (o.kind == Kind::Unknown || o.text("source") == Some("arrow_release"))
                        && o.sprite.is_none()
                        && o.fields.get("skills").and_then(|v| n(v, "0")) == Some(1)
                }))
            .then_some(id)
        });
        let Some(uid) = candidates.next() else { return };
        if candidates.next().is_some() {
            return;
        }
        let plate = key.and_then(|id| self.objects.remove(&id));
        let Some(object) = self.objects.get_mut(&uid) else {
            return;
        };
        if let Some(plate) = plate {
            self.map.traps.unlinked.remove(&cell);
            object.position = plate.position;
            object.fields.extend(plate.fields);
            object
                .fields
                .insert("source".into(), "map_and_contact".into());
            row["map_object_id"] = key.into();
        } else {
            object.position = Some((f64::from(cell.0) * 16. + 8., f64::from(cell.1) * 16. + 8.));
            object
                .fields
                .insert("source".into(), "arrow_lane_contact".into());
            object.fields.insert("z".into(), 0.into());
            object
                .fields
                .insert("name".into(), "Arrow trap pressure plate [inferred]".into());
        }
        object.kind = Kind::PressurePlate;
        object.fields.insert("state".into(), "on".into());
        object
            .fields
            .insert("possible_trigger_uid".into(), actor.into());
        row["plate_uid"] = uid.into();
    }

    pub(super) fn falling_boulder(&mut self, row: &mut Value, now: Instant) {
        let Some((boulder, (x, y))) = n(row, "uid").zip(f(row, "x").zip(f(row, "y"))) else {
            return;
        };
        if !f(row, "z").is_some_and(|z| z < 0.) {
            return;
        }
        // actBoulderTrap broadcasts 150 at the trap, and spawns the
        // falling boulder exactly one tile away. Rolling boulders do not
        // establish a lane. Require one unambiguous release position.
        let mut releases = self.sounds.iter().filter(|s| {
            s.sound == 150
                && now.saturating_duration_since(s.at) <= CORRELATION
                && ((x == s.x && (y - s.y).abs() == 16.) || (y == s.y && (x - s.x).abs() == 16.))
        });
        let Some(&sound) = releases.next() else {
            return;
        };
        if releases.next().is_some() {
            return;
        }
        self.launch(row, Site::Boulder, sound, None);
        let hints = &mut self.map.traps;
        // Simultaneous traps can fire a few ticks apart. Keep a
        // signal only for the unique closest release in time.
        let mut ids: Vec<_> = hints
            .recent
            .iter()
            .filter_map(|&(id, t)| {
                let competing = self.sounds.iter().any(|other| {
                    other.sound == 150
                        && (other.x != sound.x || other.y != sound.y)
                        && difference(t, other.at) <= difference(t, sound.at)
                });
                (id < boulder
                    && now.saturating_duration_since(t) <= CORRELATION
                    && !competing
                    && self.objects.get(&id).is_some_and(unidentified_signal))
                .then_some(id)
            })
            .collect();
        ids.sort_unstable();
        ids.dedup();
        let (first, second) = match *ids.as_slice() {
            [id] if hints
                .recent
                .iter()
                .any(|&(uid, at)| uid == id && difference(at, sound.at) <= SWITCH_DELAY) =>
            {
                (id, id)
            }
            [first, second] if second - first <= MAX_SPAN && (second - first).is_multiple_of(2) => {
                (first, second)
            }
            [_, _] => {
                // A shared circuit may fire both arrow and boulder traps.
                // When the two UIDs cannot form one lane, use only the
                // single signal immediately AFTER the rock was released.
                let mut impact = hints.recent.iter().filter(|(id, t)| {
                    ids.contains(id) && *t > sound.at && difference(*t, sound.at) <= SWITCH_DELAY
                });
                let Some(&(id, _)) = impact.next() else {
                    return;
                };
                if impact.next().is_some() {
                    return;
                }
                (id, id)
            }
            _ => return,
        };
        let span = second - first;
        if !span.is_multiple_of(2) || span > MAX_SPAN || hints.lanes.len() >= MAX_SOUNDS {
            return;
        }
        // With an incomplete generator log we can still infer the type
        // and link the boulder. Only give coordinates when the first UID
        // is fixed by the room boundary, adjacent lane or entire span.
        let anchored = self.map.after_rooms.is_some_and(|end| first == end + 1)
            || hints.lanes.iter().any(|r| first == r.last + 3)
            || span == MAX_SPAN;
        let lane = Lane {
            first,
            last: second,
            anchored,
            released_at: sound.at,
            origin: (x, y),
            step: (x - sound.x, y - sound.y),
            boulder,
        };
        hints.lanes.push(lane);
        self.mark_plate(first, lane);
        if second != first {
            self.mark_plate(second, lane);
        }
    }

    fn mark_plate(&mut self, uid: u64, lane: Lane) {
        let Some(object) = self.entity_mut(uid) else {
            return;
        };
        if object.sprite.is_some() || !matches!(object.kind, Kind::Unknown | Kind::PressurePlate) {
            return;
        }
        let step = ((uid - lane.first) / 2) as f64;
        object.kind = Kind::PressurePlate;
        if lane.anchored {
            object.position = Some((
                lane.origin.0 + step * lane.step.0,
                lane.origin.1 + step * lane.step.1,
            ));
            object.fields.insert("z".into(), 0.into());
        }
        object.fields.insert(
            "boulder_origin".into(),
            json!({"x":lane.origin.0,"y":lane.origin.1}),
        );
        object
            .fields
            .insert("name".into(), "Boulder pressure plate [inferred]".into());
        object.fields.insert("source".into(), "boulder_lane".into());
        object.fields.insert("state".into(), "on".into());
        object
            .fields
            .insert("boulder_uid".into(), lane.boulder.into());
        object.fields.insert("evidence_sound_id".into(), 150.into());
    }
}

#[cfg(test)]
mod tests {
    use super::super::Opcode;
    use super::*;
    use std::time::Duration;

    fn signal(tr: &mut EventTracker, uid: u64, now: Instant) {
        tr.observe(
            Opcode::ENTS,
            &mut json!({"uid":uid,"skill":0,"value":1}),
            now,
        );
    }

    #[test]
    fn plate_inference_requires_both_bounds_of_the_generated_trap_region() {
        let mut tr = EventTracker::default();
        let now = Instant::now();
        tr.map.after_rooms = Some(12577);
        signal(&mut tr, 12600, now);
        assert_eq!(tr.objects[&12600].kind, Kind::Unknown);
        tr.remember_population(12651, now);
        for id in [12577, 12618, 12651] {
            signal(&mut tr, id, now);
        }
        assert_eq!(tr.objects[&12618].kind, Kind::PressurePlate);
        assert_eq!(tr.objects[&12618].position, None);
        assert_eq!(tr.objects[&12600].kind, Kind::PressurePlate);
        for id in [12577, 12651] {
            assert_eq!(tr.objects[&id].kind, Kind::Unknown);
        }
    }

    #[test]
    fn spear_timer_disambiguates_the_shared_gate_sound_only_for_the_same_trap() {
        let now = Instant::now();
        for (status, timer, seq, expected) in [
            (1, 61, 103, Kind::SpearTrap),
            (0, 0, 103, Kind::SpearTrap),
            (0, 0, 104, Kind::Unknown),
            (1, 62, 103, Kind::Unknown),
        ] {
            let mut tr = EventTracker::default();
            signal(&mut tr, 12672, now);
            // SAFE numbers are consecutive for the sound, status and
            // extension timer. The plate has its own adjacent UID.
            for (op, sequence, packet) in [
                (
                    Opcode::SNDP,
                    101,
                    json!({"sound":82,"volume":64,"x":456,"y":424}),
                ),
                (
                    Opcode::ENTS,
                    102,
                    json!({"uid":12671,"skill":3,"value":status}),
                ),
                (
                    Opcode::ENTS,
                    seq,
                    json!({"uid":12671,"skill":4,"value":timer}),
                ),
            ] {
                tr.observe(
                    op,
                    &mut json!({"sender":0,"sequence":sequence,"packet":packet}),
                    now,
                );
            }
            assert_eq!(tr.objects[&12671].kind, expected);
            if expected == Kind::SpearTrap {
                assert_eq!(tr.objects[&12671].position, Some((456., 424.)));
                assert_eq!(tr.objects[&12672].fields["trap_uid"], 12671);
                assert_eq!(tr.objects[&12672].kind, Kind::PressurePlate);
            } else {
                assert_eq!(tr.objects[&12672].kind, Kind::Unknown);
            }
        }
    }

    fn drop_at(tr: &mut EventTracker, x: f64, now: Instant) {
        tr.observe(
            Opcode::SNDP,
            &mut json!({"sound":150,"volume":128,"x":616,"y":72}),
            now,
        );
        tr.observe(Opcode::ENTU,&mut json!({"uid":3778,"sprite":245,"skill_2":(-16i32) as u32,"x":x,"y":72,"z":-61.875}),now);
    }

    #[test]
    fn swamp_lane_keeps_the_gap_and_waits_for_a_position_anchor() {
        let now = Instant::now();
        let mut tr = EventTracker::default();
        // Two separate plates fire near the release. No local room layout.
        signal(&mut tr, 3333, now);
        signal(&mut tr, 3323, now);
        drop_at(&mut tr, 600., now);
        assert_eq!(tr.objects[&3333].kind, Kind::PressurePlate);
        assert_eq!(tr.objects[&3323].fields["boulder_uid"], 3778);
        assert_eq!(tr.objects[&3323].position, None);
        assert!(!tr.objects.contains_key(&3325));
        for uid in [3325, 3327, 3329, 3331, 3335, 3337, 3339, 3341] {
            signal(&mut tr, uid, now);
        }
        assert_eq!(tr.objects[&3323].position, Some((600., 72.)));
        assert_eq!(tr.objects[&3333].position, Some((520., 72.)));
        assert_eq!(tr.objects[&3341].position, Some((456., 72.)));
        // A circuit node and an eleventh tile are outside this lane.
        for uid in [3324, 3343] {
            signal(&mut tr, uid, now);
            assert_eq!(tr.objects[&uid].kind, Kind::Unknown);
        }
    }

    #[test]
    fn a_late_impact_can_extend_the_lane_backwards_once() {
        let now = Instant::now();
        let mut tr = EventTracker::default();
        signal(&mut tr, 3335, now);
        drop_at(&mut tr, 600., now);
        signal(&mut tr, 3323, now + Duration::from_millis(33));
        signal(&mut tr, 3325, now + Duration::from_millis(710));
        signal(&mut tr, 3321, now + Duration::from_secs(2));
        for id in [3323, 3325, 3335] {
            assert_eq!(tr.objects[&id].kind, Kind::PressurePlate);
        }
        assert_eq!(tr.objects[&3321].kind, Kind::Unknown);
    }

    #[test]
    fn boulder_needs_an_unambiguous_recent_cardinal_release() {
        let now = Instant::now();
        for (pair, delta, x) in [
            ([3323, 3325], 151, 600.),
            ([3323, 3324], 0, 600.),
            ([3323, 3343], 0, 600.),
            ([3323, 3325], 0, 600.5),
        ] {
            let mut tr = EventTracker::default();
            for id in pair {
                signal(&mut tr, id, now);
            }
            drop_at(&mut tr, x, now + Duration::from_millis(delta));
            assert_eq!(tr.objects[&3323].kind, Kind::Unknown);
        }
        let mut tr = EventTracker::default();
        tr.map.after_rooms = Some(3322);
        for id in [3323, 3325] {
            signal(&mut tr, id, now);
        }
        drop_at(&mut tr, 600., now);
        assert_eq!(tr.objects[&3325].position, Some((584., 72.)));
        tr.reset_world();
        signal(&mut tr, 3327, now);
        assert_eq!(tr.objects[&3327].kind, Kind::Unknown);
    }
}

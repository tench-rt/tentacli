//! Reconcile optional map estimates with host observations for one floor.
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::catalog::read;
use super::lmp::Map;
use super::rooms::{self, Room};
use super::walls::Walls;
use super::{EventTracker, Kind, LOCAL, MAX_ENTITIES};

// The high word separates local records from 32-bit wire UIDs and
// from wall keys (1). It never appears in an outgoing packet.
const MAP_KEY: u64 = 2 << 32;

pub(super) fn unlinked(id: u64) -> bool {
    id >> 32 == 2
}

#[derive(Default)]
pub(super) struct Maps {
    dir: PathBuf,
    levels: [Vec<String>; 2],
    pub liquids: HashSet<u32>,
}

#[derive(Default)]
pub(super) struct MapHints {
    pub player_starts: HashSet<u64>,
    pub npc_names: HashMap<u64, String>,
    pub fixed_items: HashMap<u64, u64>,
    pub gates: HashSet<(u32, u32)>,
    pub walls: Walls,
    pending: Vec<Room>,
    retry: u8,
    pub loaded: bool,
    pub after_rooms: Option<u64>,
    initial_monsters: BTreeSet<u64>,
    first_spawn: Option<Instant>,
    pub traps: super::traps::TrapHints,
    pub fountain_effect: Option<u32>,
    pub station_users: [Option<(u64, Instant)>; super::LOBBY_SLOTS],
    pub pedestal_hints: HashMap<u64, u64>,
}

impl Maps {
    pub fn load(dir: &Path) -> Self {
        let levels = ["levels.txt", "secretlevels.txt"].map(|file| {
            let Some(bytes) = read(&dir.join(file)) else {
                return Vec::new();
            };
            // Level numbers are bytes. Preserve missing entries so later
            // levels cannot silently shift to another index.
            String::from_utf8_lossy(&bytes)
                .lines()
                .take(256)
                .map(|line| line.trim().to_owned())
                .collect()
        });
        let mut liquids = HashSet::new();
        if let Some(bytes) = dir
            .parent()
            .and_then(|root| read(&root.join("images/tiles.txt")))
        {
            for (id, line) in String::from_utf8_lossy(&bytes).lines().enumerate() {
                let name = line.to_ascii_lowercase();
                if ["water", "swimtile", "lava"]
                    .iter()
                    .any(|key| name.contains(key))
                {
                    liquids.insert(id as u32);
                }
            }
        }
        Self {
            dir: dir.to_owned(),
            levels,
            liquids,
        }
    }

    fn level(&self, level: u64, secret: u64) -> Option<&str> {
        let levels = self.levels.get(usize::try_from(secret).ok()?)?;
        // Barony 5.0.2 stops at the last manifest line on an overshoot.
        // LVLC retains the requested floor number even when the map repeats.
        levels
            .get(usize::try_from(level).ok()?)
            .or_else(|| levels.last())
            .map(String::as_str)
    }
}

impl EventTracker {
    pub(super) fn load_map(&mut self, level: u64, secret: u64, seed: u64, base: u64) {
        let maps = &LOCAL.maps;
        let Some(line) = maps.level(level, secret) else {
            return;
        };
        if let Some(name) = line.strip_prefix("map:") {
            if let Some(map) = Map::open(&maps.dir, name.trim()) {
                self.map.loaded = true;
                self.map.walls.configure(&map);
                self.place_map(&map, base, Some((0, 0)), false);
            }
        } else if let Some(set) = line.strip_prefix("gen:") {
            // The first LVLC can precede the game's final generator log line.
            // Retry at most twice on subsequent checks for this exact floor.
            self.map.retry += 1;
            let Some((floor, rooms)) = rooms::generated(&maps.dir, set.trim(), seed, base) else {
                return;
            };
            self.map.retry = 0;
            self.map.loaded = true;
            self.map.walls.configure(&floor);
            self.map.after_rooms = rooms
                .last()
                .filter(|r| r.linked)
                .map(|r| r.base + r.map.records.len() as u64);
            for room in rooms {
                if room.map.file.starts_with("orb_") {
                    for (ordinal, record) in room.map.records.iter().rev().enumerate() {
                        if record.editor == 116 && (0..=3).contains(&record.attrs[0]) {
                            self.map
                                .pedestal_hints
                                .insert(room.base + ordinal as u64, record.attrs[0] as u64 + 1);
                        }
                    }
                }
                if room.linked {
                    self.place_map(&room.map, room.base, room.origin, true);
                } else if room.origin.is_some() {
                    self.place_map(&room.map, MAP_KEY | room.base, room.origin, true);
                }
                if room.origin.is_none()
                    && room.map.records.iter().any(|r| matches!(r.editor, 1 | 35))
                {
                    self.map.pending.push(room);
                }
            }
        }
    }

    // On a floor with unlogged rooms, do not bind marker ordinals to
    // wire UIDs up front. A matching host skill can corroborate an exact
    // candidate. Never shift every subsequent marker after a single hit.
    pub(super) fn match_marker(&mut self, uid: u64, skill: u64, val: i64) {
        if self.objects.contains_key(&uid) || uid == 0 || uid > i32::MAX as u64 {
            return;
        }
        let local = MAP_KEY | uid;
        let Some(candidate) = self.objects.get(&local) else {
            return;
        };
        if !matches!(
            (candidate.kind, skill, val),
            (Kind::LightSource, 10, 0 | 1)
                | (Kind::PressurePlate | Kind::Button, 0, 0 | 1)
                | (Kind::Campfire, 3, 0)
                | (Kind::Fountain | Kind::Sink, 0, 0)
                | (Kind::DaedalusShrine, 7, 0..=250)
                | (Kind::AssistShrine, 0, 0..)
        ) {
            return;
        }
        let Some(mut object) = self.objects.remove(&local) else {
            return;
        };
        if object.kind == Kind::PressurePlate {
            self.map.traps.unlink_plate(local);
        }
        object
            .fields
            .insert("source".into(), "map_and_skill".into());
        self.objects.insert(uid, object);
    }

    // generateDungeon allocates monsters, loot and campfires together,
    // before assignActions adds moving doors, gates and their child UIDs.
    // Use only the opening snapshot burst, never a later wandering summon.
    pub(super) fn remember_population(&mut self, uid: u64, now: Instant) {
        if self.map.after_rooms.is_none_or(|end| uid <= end) {
            return;
        }
        let first = *self.map.first_spawn.get_or_insert(now);
        // Local limits keep the evidence close to the loading boundary.
        if now.saturating_duration_since(first) < Duration::from_millis(500)
            && self.map.initial_monsters.len() < 256
        {
            let first_monster = self.map.initial_monsters.is_empty();
            self.map.initial_monsters.insert(uid);
            if first_monster {
                self.resolve_early_plates(now);
            }
        }
    }

    pub(super) fn generated_trap_range(&self, uid: u64) -> bool {
        // generateDungeon appends trap, plate and circuit records between
        // the room list and the monster population. Of these, only the
        // pressure plates broadcast ENTS skill[0] when stepped on.
        self.map.after_rooms.is_some_and(|end| uid > end)
            && self
                .map
                .initial_monsters
                .first()
                .is_some_and(|&first| uid < first)
    }

    pub(super) fn possible_campfire(&self, id: u64) -> bool {
        // A silent skill[3]=0 between two nearby generated monster UIDs
        // matches actCampfire's last torch. Refuse unbounded gaps.
        let nearby = &self.map.initial_monsters;
        nearby.range(id.saturating_sub(6)..id).next().is_some()
            && nearby.range(id + 1..=id + 6).next().is_some()
    }

    pub(super) fn retry_layout(&mut self) -> bool {
        if (1..3).contains(&self.map.retry)
            && let Some((level, secret, seed, base)) = self.level
        {
            self.load_map(level, secret, seed, base);
            return self.map.retry == 0;
        }
        false
    }

    // Entrance and shop rooms without variants lack logged coordinates.
    // Use the first centered ENTU for the matching player/vendor UID only.
    pub(super) fn locate_room(&mut self, uid: u64, kind: Kind, position: (f64, f64)) {
        let editor = match kind {
            Kind::Player => 1,
            Kind::Vendor => 35,
            _ => return,
        };
        let Some((idx, offset)) = self.map.pending.iter().enumerate().find_map(|(idx, room)| {
            let ordinal = usize::try_from(uid.checked_sub(room.base)?).ok()?;
            let record = room.map.records.iter().rev().nth(ordinal)?;
            if record.editor != editor {
                return None;
            }
            let x = (position.0 - f64::from(record.x) - 8.0) / 16.0;
            let y = (position.1 - f64::from(record.y) - 8.0) / 16.0;
            if x.fract() != 0.0 || y.fract() != 0.0 || x < 0.0 || y < 0.0 {
                return None;
            }
            let offset = (x as u32, y as u32);
            self.map
                .walls
                .fits(&room.map, offset)
                .then_some((idx, offset))
        }) else {
            return;
        };
        let room = self.map.pending.swap_remove(idx);
        self.place_map(&room.map, room.base, Some(offset), true);
    }

    fn place_map(&mut self, map: &Map, base: u64, origin: Option<(u32, u32)>, generated: bool) {
        if let Some(origin) = origin {
            self.map.walls.add(map, origin, &LOCAL.maps.liquids);
        }
        let linked = !unlinked(base);
        for (index, record) in map.records.iter().enumerate() {
            // loadMap assigns UIDs in file order. A temporary room instead
            // prepends entities to a list, which generateDungeon copies back
            // in reverse order. Every record consumes an ID, even a trigger.
            let ordinal = if generated {
                map.records.len() - 1 - index
            } else {
                index
            };
            let id = base + ordinal as u64;
            let pos = if let Some((x, y)) = origin {
                let Some(x) = (x * 16).checked_add_signed(record.x) else {
                    continue;
                };
                let Some(y) = (y * 16).checked_add_signed(record.y) else {
                    continue;
                };
                if generated {
                    if !self.map.walls.contains(x / 16, y / 16) {
                        continue;
                    }
                } else if map.tile(x / 16, y / 16).is_none() {
                    continue;
                }
                Some((f64::from(x) + 8., f64::from(y) + 8.))
            } else {
                None
            };
            // Editor numbers 0 and 1 are reserved. A fixed item is two
            // higher than its ITMU type. Keep a hint, not a second drop.
            if linked {
                if record.editor == 8 && record.attrs[0] >= 2 {
                    self.map
                        .fixed_items
                        .insert(id, (record.attrs[0] - 2) as u64);
                }
                if record.editor == 1 {
                    self.map.player_starts.insert(id);
                }
                if super::lmp::is_monster(record.editor)
                    && let Some(name) = &record.name
                {
                    self.map.npc_names.insert(id, name.clone());
                }
            }
            if matches!(record.editor, 19 | 20 | 113 | 114)
                && let Some((x, y)) = pos
            {
                // A gate is a child of the frame with its own later UID.
                self.map.gates.insert((x as u32, y as u32));
            }
            if self.objects.get(&id).is_some_and(|o| {
                o.confirmed
                    || o.tick.is_some()
                    || o.position.is_some()
                    || !matches!(o.kind, Kind::Unknown) && !o.fields.contains_key("map_file")
            }) {
                continue;
            }
            let Some(mut estimate) = record.placement(map, pos) else {
                continue;
            };
            if !linked
                && estimate.kind == Kind::PressurePlate
                && let Some(point) = pos
            {
                self.map.traps.record_plate(id, point);
            }
            let object = if linked {
                let Some(object) = self.entity_mut(id) else {
                    continue;
                };
                object
            } else {
                if self.objects.len() >= MAX_ENTITIES {
                    continue;
                }
                self.objects.entry(id).or_default()
            };
            estimate
                .fields
                .insert("map_file".into(), map.file.as_str().into());
            estimate
                .fields
                .insert("editor_sprite".into(), record.editor.into());
            estimate.fields.insert("source".into(), "local_map".into());
            if estimate.sprite.is_some() {
                estimate
                    .fields
                    .insert("model_source".into(), "local_map".into());
                estimate.update_model(&LOCAL);
                if matches!(estimate.kind, Kind::Decoration | Kind::Breakable)
                    && estimate.text("name").is_none_or(|name| {
                        matches!(name, "Decoration [map]" | "Ceiling tile [map]")
                    })
                    && let Some(label) = estimate.text("model_label")
                {
                    let name = format!("{label} [map]");
                    estimate.fields.insert("name".into(), name.into());
                }
            }
            // A late layout may enrich a partial ENTS, never discard the delta.
            if let Some(position) = estimate.position {
                object.position = Some(position);
            }
            object.kind = estimate.kind;
            object.sprite = estimate.sprite;
            for (key, value) in estimate.fields {
                object.fields.entry(key).or_insert(value);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::lmp::parse;
    use super::*;
    use crate::plugins::games::barony::{
        events::{EventTracker, Kind},
        opcodes::Opcode,
    };
    use serde_json::json;
    use std::time::Instant;

    #[test]
    fn jumps_past_the_manifest_reuse_the_last_map_of_that_branch() {
        let maps = Maps {
            levels: [vec!["map: start".into(), "map: sanctum".into()], vec![]],
            ..Maps::default()
        };
        assert_eq!(maps.level(0, 0), Some("map: start"));
        assert_eq!(maps.level(51, 0), Some("map: sanctum"));
        assert_eq!(maps.level(51, 1), None);
        assert_eq!(maps.level(51, 2), None);
    }

    fn fixture() -> Vec<u8> {
        // A 2x2 LMP, one ceiling record and one torch per wall direction.
        let mut bytes = b"BARONY LMPV2.9".to_vec();
        bytes.extend([0; 64]);
        bytes.extend(2_u32.to_le_bytes());
        bytes.extend(2_u32.to_le_bytes());
        bytes.extend([0; (17 + 2 * 2 * 3) * 4]);
        bytes.extend(5_u32.to_le_bytes());
        bytes.extend(119_u32.to_le_bytes());
        bytes.extend([0; (4 + 2) * 4]); // Tile attributes and X/Y.
        for sprite in 4_u32..=7 {
            bytes.extend(sprite.to_le_bytes());
            bytes.extend(16_u32.to_le_bytes());
            bytes.extend(0_u32.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn lmp_counts_non_torches_and_rejects_incomplete_layouts() {
        let mut bytes = fixture();
        let map = parse(&bytes).unwrap();
        let mut tr = EventTracker::default();
        tr.place_map(&map, 1, Some((0, 0)), false);
        let positions: Vec<_> = (1..=4)
            .map(|id| {
                let (x, y) = tr.objects[&(id + 1)].position.unwrap();
                (id, x as u32, y as u32)
            })
            .collect();
        assert_eq!(positions, [(1, 17, 8), (2, 24, 1), (3, 31, 8), (4, 24, 15)]);
        for end in 0..bytes.len() {
            assert!(parse(&bytes[..end]).is_none());
        }
        bytes[78..82].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(parse(&bytes).is_none());
        assert!(Map::open(Path::new("."), "../start").is_none());
    }

    #[test]
    fn unlogged_rooms_keep_signed_offsets_but_require_evidence_for_uids() {
        let mut map = parse(&fixture()).unwrap();
        map.records.truncate(1);
        map.records[0].editor = 34; // Permanent pressure plate.
        map.records[0].x = -16;
        map.records[0].y = 0;
        let mut tr = EventTracker::default();
        tr.map.walls.configure(&map);
        // A subroom can extend one tile to the left of its own origin.
        map.width = 1;
        tr.place_map(&map, MAP_KEY | 300, Some((1, 0)), true);
        assert!(!tr.objects.contains_key(&300));
        assert_eq!(tr.objects[&(MAP_KEY | 300)].position, Some((8., 8.)));
        let now = Instant::now();
        tr.observe(
            Opcode::ENTS,
            &mut json!({"uid":304,"skill":0,"value":1}),
            now,
        );
        assert_eq!(tr.objects[&304].kind, Kind::Unknown);
        let mut player = json!({"uid":500,"sprite":114,"skill_2":0,"x":20,"y":8,"z":-1});
        tr.observe(Opcode::ENTU, &mut player, now);
        assert_eq!(tr.objects[&304].kind, Kind::Unknown);
        player["x"] = 8.into();
        tr.observe(Opcode::ENTU, &mut player, now);
        assert_eq!(player["plate_uid"], 304);
        assert!(!tr.objects.contains_key(&(MAP_KEY | 300)));
        assert_eq!(tr.objects[&304].kind, Kind::PressurePlate);
        assert_eq!(tr.objects[&304].fields["possible_trigger_uid"], 500);
        assert!(!tr.objects[&304].confirmed);
    }

    #[test]
    fn a_light_signal_confirms_one_marker_without_shifting_its_neighbours() {
        let mut tr = EventTracker::default();
        for id in [7177, 7178] {
            tr.objects.entry(MAP_KEY | id).or_default().kind = Kind::LightSource;
        }
        let now = Instant::now();
        let mut on = json!({"uid":7177,"skill":10,"value":1});
        tr.observe(Opcode::ENTS, &mut on, now);
        assert_eq!(on["event"]["type"], "light.on");
        assert_eq!(tr.objects[&7177].kind, Kind::LightSource);
        assert!(!tr.objects.contains_key(&(MAP_KEY | 7177)));
        assert!(tr.objects.contains_key(&(MAP_KEY | 7178)));
        assert!(!tr.objects.contains_key(&7178));
        tr.observe(
            Opcode::ENTS,
            &mut json!({"uid":9000,"skill":10,"value":1}),
            now,
        );
        assert_eq!(tr.objects[&9000].kind, Kind::Unknown);
    }

    #[test]
    fn map_and_two_initial_skills_identify_a_green_orb_pedestal() {
        let mut tr = EventTracker::default();
        tr.map.pedestal_hints.insert(5444, 4);
        let now = Instant::now();
        for skill in [0, 1] {
            tr.observe(
                Opcode::ENTS,
                &mut json!({"uid":5444,"skill":skill,"value":4}),
                now,
            );
        }
        let base = &tr.objects[&5444];
        assert_eq!(base.kind, Kind::Pedestal);
        assert_eq!(base.sprite, Some(601));
        assert_eq!(base.text("orb_color"), Some("Green"));
        tr.observe(
            Opcode::ENTS,
            &mut json!({"uid":5444,"skill":0,"value":0}),
            now,
        );
        assert_eq!(tr.objects[&5444].fields["occupied"], false);
        assert_eq!(tr.objects[&5444].text("orb_color"), Some("Green"));
    }

    #[test]
    fn silent_extinguishing_is_limited_to_the_generated_population() {
        let mut tr = EventTracker::default();
        tr.map.after_rooms = Some(2420);
        let now = Instant::now();
        for id in [2479, 2483] {
            tr.remember_population(id, now);
        }
        for id in [2482, 2490] {
            tr.observe(
                Opcode::ENTS,
                &mut json!({"uid":id,"skill":3,"value":0}),
                now,
            );
        }
        assert_eq!(tr.objects[&2482].kind, Kind::Campfire);
        assert!(!tr.objects[&2482].confirmed);
        assert_eq!(tr.objects[&2490].kind, Kind::Unknown);
    }

    #[test]
    fn host_packets_supersede_map_estimates_and_level_checks_keep_deletions() {
        let mut tr = EventTracker::default();
        let now = Instant::now();
        let mut map = parse(&fixture()).unwrap();
        map.file = "test.lmp".into();
        tr.place_map(&map, 100, Some((0, 0)), false);
        assert_eq!(tr.objects[&101].text("source"), Some("local_map"));
        assert!(!tr.objects[&101].confirmed);
        tr.observe(Opcode::ENTD, &mut json!({"uid":101}), now);
        tr.observe(
            Opcode::ENTU,
            &mut json!({"uid":102,"sprite":186,"x":1,"y":2}),
            now,
        );
        tr.place_map(&map, 100, Some((0, 0)), false);
        assert!(!tr.objects.contains_key(&101));
        let gate = &tr.objects[&102];
        assert_eq!(gate.kind, Kind::Gate);
        assert!(gate.confirmed && !gate.fields.contains_key("map_file"));
        assert_eq!(tr.name(gate), "");
    }

    // Optional local audit for a new Barony release. No maps are bundled
    // with Tentacli and no installed files are modified by this test.
    #[test]
    #[ignore = "requires an installed Barony data directory"]
    fn all_installed_levels_and_room_templates_parse() {
        let maps = &LOCAL.maps;
        let mut slots = 0;
        for (track, levels) in maps.levels.iter().enumerate() {
            assert!(
                !levels.is_empty(),
                "Missing level manifest for track {track}"
            );
            for entry in levels {
                let (mode, set) = entry.split_once(':').unwrap();
                let set = set.trim();
                let map =
                    Map::open(&maps.dir, set).unwrap_or_else(|| panic!("Invalid level {set}"));
                match mode {
                    "map" => {}
                    "gen" => assert!(
                        Map::open(&maps.dir, &format!("{set}00")).is_some(),
                        "Missing entrance for {set}"
                    ),
                    _ => panic!("Unsupported level mode {mode}"),
                }
                assert!(map.width > 0 && map.height > 0);
                slots += 1;
            }
        }
        let mut count = 0;
        let mut records = 0;
        let mut markers = std::collections::BTreeSet::new();
        let mut kinds = std::collections::BTreeMap::new();
        let mut other = std::collections::BTreeMap::new();
        for entry in std::fs::read_dir(&maps.dir).unwrap() {
            let path = entry.unwrap().path();
            if path
                .extension()
                .is_none_or(|ext| !ext.eq_ignore_ascii_case("lmp"))
            {
                continue;
            }
            let stem = path.file_stem().unwrap().to_str().unwrap();
            let map = Map::open(&maps.dir, stem)
                .unwrap_or_else(|| panic!("Invalid LMP record layout in {stem}"));
            count += 1;
            records += map.records.len();
            for record in &map.records {
                markers.insert(record.editor);
                if let Some(object) = record.placement(&map, Some((8., 8.))) {
                    assert_ne!(
                        object.kind,
                        Kind::Unknown,
                        "{stem} editor {}",
                        record.editor
                    );
                    *kinds.entry(object.kind.label()).or_insert(0_u32) += 1;
                } else {
                    // Host assigns live players/monsters. Editor 18 is a
                    // circuit link, 28/41 remove themselves in actLiquid,
                    // and 216 marks a wall. A future editor ID must be audited.
                    assert!(
                        super::super::lmp::is_monster(record.editor)
                            || matches!(record.editor, 0 | 1 | 18 | 28 | 41 | 179 | 216),
                        "{stem}: unreviewed editor {}",
                        record.editor
                    );
                    *other.entry(record.editor).or_insert(0_u32) += 1;
                }
            }
        }
        assert!(count > 0);
        println!(
            "{slots} campaign slots, {count} maps, {records} records, {} editor IDs",
            markers.len()
        );
        println!("Static placement types {kinds:?}");
        println!("Runtime and control markers {other:?}");
    }
}

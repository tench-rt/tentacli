//! LEAD goes only to a recruit's owner. For followers carried to a new
//! floor, the local host may also have an entry in a multiplayer save.
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, Instant};

use super::catalog::read;
use super::{Kind, LOCAL, Object};

#[derive(Deserialize)]
struct Save {
    mapseed: u32,
    dungeon_lvl: u32,
    level_track: u32,
    players: Vec<Player>,
}

#[derive(Deserialize)]
struct Player {
    #[serde(default)]
    followers: Vec<Ally>,
}

#[derive(Deserialize)]
struct Ally {
    name: String,
    #[serde(rename = "type")]
    species: u32,
    sex: u32,
    appearance: u32,
}

impl Ally {
    fn matches(&self, species: u64, sprite: u64) -> bool {
        if u64::from(self.species) != species {
            return false;
        }
        if species != 1 {
            return true;
        }
        // monster_human.cpp uses four disjoint blocks of head models.
        // Match all three fields before assigning a saved human's name.
        if self.sex > 1 {
            return false;
        }
        let head = match self.appearance {
            0..=4 => 113 + 12 * self.sex + self.appearance,
            5 => 332 + self.sex,
            6..=11 => 341 + 13 * self.sex + self.appearance - 6,
            12..=17 => 367 + 13 * self.sex + self.appearance - 12,
            _ => return false,
        };
        sprite == u64::from(head)
    }
}

#[derive(Default)]
pub(super) struct Roster {
    start: Option<Instant>,
    level: Option<(u64, u64, u64)>,
    pending: HashSet<u64>,
    players: Vec<Player>,
    used: HashSet<(usize, usize)>,
    previous: HashMap<(u64, u64), Option<String>>,
}

impl Roster {
    // A follower gets a fresh UID when the party changes floors. Only
    // reuse an observed human name for a unique leader + head combination.
    // Count unnamed lookalikes too. RSTR and LVLR never carry this cache.
    pub fn continuing<'a>(objects: impl Iterator<Item = &'a Object>) -> Self {
        let mut next = Self::default();
        for object in objects.filter(|o| o.role() == Kind::Follower && o.human_head()) {
            let Some(key) = object.number("leader_slot").zip(object.sprite) else {
                continue;
            };
            let name = object
                .text("name")
                .filter(|s| !s.eq_ignore_ascii_case("Human"))
                .map(str::to_owned);
            next.previous
                .entry(key)
                .and_modify(|v| *v = None)
                .or_insert(name);
        }
        next
    }

    pub fn start(&mut self, (floor, track, seed, _): (u64, u64, u64, u64), now: Instant) {
        if seed != 0 {
            self.start = Some(now);
            self.level = Some((floor, track, seed));
        }
    }

    pub fn spawn(&mut self, uid: u64, now: Instant) {
        // Only SUMM during the initial floor transition qualifies. The
        // two-second window is a local bound, not a server guarantee.
        if self
            .start
            .is_some_and(|t| now.saturating_duration_since(t) < Duration::from_secs(2))
            && self.pending.len() < 128
        {
            self.pending.insert(uid);
        }
    }

    pub fn resolve(&mut self, uid: u64, object: &mut Object) {
        if !self.pending.contains(&uid)
            || object.role() != Kind::Follower
            || object.text("name").is_some()
        {
            return;
        }
        let (Some(slot), Some(species), Some(sprite)) = (
            object.number("leader_slot"),
            object.number("monster_type"),
            object.sprite,
        ) else {
            return;
        };
        self.pending.remove(&uid);
        if let Some(level) = self.level.take()
            && let Some(root) = LOCAL.root.as_deref()
        {
            self.players = load(root, level).unwrap_or_default();
        }
        let Some(player) = self.players.get(slot as usize) else {
            if species == 1
                && let Some(Some(name)) = self.previous.remove(&(slot, sprite))
            {
                object.fields.insert("name".into(), name.into());
                object
                    .fields
                    .insert("name_source".into(), "previous_floor".into());
            }
            return;
        };
        let mut matches = player
            .followers
            .iter()
            .enumerate()
            .filter(|(_, a)| a.matches(species, sprite));
        let Some((index, ally)) = matches.next() else {
            return;
        };
        if matches.next().is_some()
            || !self.used.insert((slot as usize, index))
            || ally.name.trim().is_empty()
        {
            return;
        }
        object
            .fields
            .insert("name".into(), ally.name.as_str().into());
        object
            .fields
            .insert("name_source".into(), "local_save".into());
    }
}

fn load(root: &Path, level: (u64, u64, u64)) -> Option<Vec<Player>> {
    let dir = root.join("savegames");
    let mut matched = None;
    // Read only multiplayer saves from this installation. Retain just the
    // follower fields for a unique seed, floor and normal/secret track.
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        let Some(number) = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|s| s.strip_prefix("savegame")?.strip_suffix("_mp.baronysave"))
        else {
            continue;
        };
        if number.parse::<u8>().is_err() || !entry.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        let Some(save) = read(&path).and_then(|b| serde_json::from_slice::<Save>(&b).ok()) else {
            continue;
        };
        if (
            u64::from(save.dungeon_lvl),
            u64::from(save.level_track),
            u64::from(save.mapseed),
        ) == level
        {
            if matched.is_some() {
                return None;
            }
            matched = Some(save.players);
        }
    }
    matched
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn human(name: &str, sex: u32, appearance: u32) -> Ally {
        Ally {
            name: name.to_owned(),
            species: 1,
            sex,
            appearance,
        }
    }

    fn following() -> Object {
        let mut object = Object {
            kind: Kind::Monster,
            sprite: Some(385),
            ..Default::default()
        };
        object.fields.insert("leader_slot".into(), json!(0));
        object.fields.insert("monster_type".into(), json!(1));
        object.fields.insert("follower".into(), json!(true));
        object
    }

    #[test]
    fn a_name_survives_one_floor_change_only_for_a_unique_returning_human() {
        let mut previous = following();
        previous.fields.insert("name".into(), "Robin".into());
        let unnamed = following();
        for (others, reused) in [(vec![&previous], true), (vec![&previous, &unnamed], false)] {
            let mut roster = Roster::continuing(others.into_iter());
            let now = Instant::now();
            roster.start = Some(now);
            let mut current = following();
            roster.spawn(74, now);
            roster.resolve(74, &mut current);
            assert_eq!(current.text("name"), reused.then_some("Robin"));
            let mut later = following();
            roster.spawn(75, now);
            roster.resolve(75, &mut later);
            assert!(later.text("name").is_none());
        }
    }

    #[test]
    fn only_one_matching_returning_follower_can_use_a_saved_name() {
        let mut roster = Roster {
            players: vec![Player {
                followers: vec![human("One", 1, 17), human("Two", 0, 17)],
            }],
            ..Default::default()
        };
        let now = Instant::now();
        roster.start = Some(now);
        roster.spawn(14, now);
        let mut first = following();
        roster.resolve(14, &mut first);
        assert_eq!(first.text("name"), Some("One"));
        assert_eq!(first.text("name_source"), Some("local_save"));
        let mut later = following();
        roster.spawn(15, now);
        roster.resolve(15, &mut later);
        assert!(later.text("name").is_none());
        roster.used.clear();
        roster.players[0].followers.push(human("Three", 1, 17));
        roster.spawn(16, now);
        roster.resolve(16, &mut later);
        assert!(later.text("name").is_none());
        roster.players[0].followers.pop();
        roster.spawn(17, now + Duration::from_secs(8));
        roster.resolve(17, &mut later);
        assert!(later.text("name").is_none());
    }
}

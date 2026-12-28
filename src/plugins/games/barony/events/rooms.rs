//! Optional room hints from the local game's generator. LVLC gives the
//! seed and UID base, but does not contain room choices or coordinates.
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use super::lmp::Map;

pub(super) struct Room {
    pub map: Map,
    pub base: u64,
    pub linked: bool,
    pub origin: Option<(u32, u32)>,
}

struct Layout {
    picks: Vec<Pick>,
    complete: bool,
}

struct Pick {
    name: String,
    variant: Option<char>,
    origin: Option<(u32, u32)>,
}

impl Pick {
    fn unlocated(name: String) -> Self {
        Self {
            name,
            variant: None,
            origin: None,
        }
    }

    fn parse(line: &str) -> Option<Self> {
        let (choice, rest) = line.strip_prefix("Picked level: ")?.split_once(" from ")?;
        let (count, rest) = rest.split_once(" possible rooms in submap ")?;
        // A shop logs rootMapFileName ("shop02"). Standard rooms log
        // filename ("labyrinth14.lmp"). Both select a lettered child.
        let (file, xy) = rest.split_once(" at x:")?;
        let name = file.strip_suffix(".lmp").unwrap_or(file);
        let (x, y) = xy.split_once(" y:")?;
        let choice = choice.parse::<u8>().ok()?;
        if choice == 0 || choice > count.parse::<u8>().ok()?.min(26) {
            return None;
        }
        Some(Self {
            name: name.to_owned(),
            variant: Some(char::from(b'a' + choice - 1)),
            origin: Some((x.parse().ok()?, y.parse().ok()?)),
        })
    }
}

// Read only a bounded tail of log.txt on level changes. The limit is local
// to this plugin. A truncated, missing or unrelated run supplies no hints.
pub(super) fn generated(dir: &Path, set: &str, seed: u64, base: u64) -> Option<(Map, Vec<Room>)> {
    const LIMIT: u64 = 8 * 1024 * 1024;
    let mut file = std::fs::File::open(dir.parent()?.join("log.txt")).ok()?;
    let size = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(size.saturating_sub(LIMIT)))
        .ok()?;
    let mut buf = Vec::new();
    file.take(LIMIT).read_to_end(&mut buf).ok()?;
    let layout = layout(&String::from_utf8_lossy(&buf), set, seed)?;
    let floor = Map::open(dir, set)?;
    let mut next = base + floor.records.len() as u64;
    let mut rooms = Vec::new();
    for (index, pick) in layout.picks.into_iter().enumerate() {
        let map = Map::open(dir, &pick.name)?;
        let sub = if let Some(letter) = pick.variant {
            let (dx, dy) = map.subroom()?;
            let (x, y) = pick.origin?;
            Some((
                Map::open(dir, &format!("{}{letter}", pick.name))?,
                (x.checked_add(dx)?, y.checked_add(dy)?),
            ))
        } else {
            // An unlogged selection would shift all subsequent UIDs.
            if map.subroom().is_some() {
                return None;
            }
            None
        };
        let mut add = |map: Map, origin: Option<(u32, u32)>| -> Option<()> {
            if let Some((x, y)) = origin
                && (x.checked_add(map.width)? > floor.width
                    || y.checked_add(map.height)? > floor.height)
            {
                return None;
            }
            let start = next;
            next += map.records.len() as u64;
            // Room zero is always the entrance. After a missing room,
            // logged coordinates still locate objects, but the ordinal
            // becomes only a local key, not an entity UID.
            rooms.push(Room {
                map,
                origin,
                base: start,
                linked: layout.complete || index == 0,
            });
            Some(())
        };
        add(map, pick.origin)?;
        if let Some((child, at)) = sub {
            add(child, Some(at))?;
        }
    }
    Some((floor, rooms))
}

fn layout(log: &str, set: &str, seed: u64) -> Option<Layout> {
    let start = format!("generating a dungeon from level set '{set}' (seed {seed})...");
    let mut picks = Vec::new();
    let mut shop = None;
    let mut secret = None;
    let mut orb = None;
    let mut active = false;
    let mut count = None;
    for raw in log.lines() {
        let Some((stamp, line)) = raw.split_once("] ") else {
            continue;
        };
        if stamp.len() != 9
            || !stamp.starts_with('[')
            || !stamp[1..].bytes().all(|c| c.is_ascii_digit() || c == b'-')
        {
            continue;
        }
        if line.starts_with("generating a dungeon from level set ") {
            active = line == start;
            if active {
                count = None;
                shop = None;
                secret = None;
                orb = None;
                picks.clear();
            }
        } else if active {
            if let Some(tail) = line.strip_prefix("successfully generated a dungeon with ") {
                count = Some(tail.split_once(" rooms")?.0.parse::<usize>().ok()?);
                active = false;
            } else if line.starts_with("Picked level: ") {
                let pick = Pick::parse(line)?;
                if !(pick.name.starts_with(set) || pick.name.starts_with("shop"))
                    || picks.len() >= 256
                {
                    return None;
                }
                picks.push(pick);
            } else if let Some(name) = line
                .strip_prefix("LoadMap ")
                .and_then(|s| s.rsplit(['/', '\\']).next()?.strip_suffix(".lmp"))
            {
                if name.starts_with("shop") && name.ends_with(|c: char| c.is_ascii_digit()) {
                    shop = Some(name.to_owned());
                }
                if name.strip_suffix("secret") == Some(set) {
                    secret = Some(name.to_owned());
                }
                if matches!(name, "orb_blue" | "orb_red" | "orb_green") {
                    orb = Some(name.to_owned());
                }
            }
        }
    }
    // maps.cpp reserves room 0 for the entrance, then the optional secret
    // exit and the shop. Only rooms with submap choices log their origin.
    let entrance = format!("{set}00");
    if !picks.iter().any(|r| r.name == entrance) {
        picks.insert(0, Pick::unlocated(entrance));
    }
    if let Some(name) = secret
        && !picks.iter().any(|r| r.name == name)
    {
        picks.insert(1, Pick::unlocated(name));
    }
    if let Some(name) = shop
        && !picks.iter().any(|r| r.name == name)
    {
        picks.insert(2.min(picks.len()), Pick::unlocated(name));
    }
    // maps.cpp reserves generation slot 4 for the orb chamber on
    // normal floors 8, 13 and 18. Its map has no logged subroom pick.
    if let Some(name) = orb {
        picks.insert(4.min(picks.len()), Pick::unlocated(name));
    }
    let count = count?;
    if picks.len() > count || count > 256 {
        return None;
    }
    Some(Layout {
        complete: picks.len() == count,
        picks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shop_variant_uses_the_bare_root_name_and_is_not_counted_twice() {
        let log = "[23-48-36] generating a dungeon from level set 'labyrinth' (seed 80)...\n\
            [23-48-36] LoadMap ./maps/shop02.lmp\n\
            [23-48-36] LoadMap ./maps/labyrinthsecret.lmp\n\
            [23-48-36] Picked level: 2 from 6 possible rooms in submap shop02 at x:5 y:5\n\
            [23-48-36] Picked level: 1 from 5 possible rooms in submap labyrinth14.lmp at x:31 y:17\n\
            [23-48-36] successfully generated a dungeon with 4 rooms, 11 monsters.";
        let plan = layout(log, "labyrinth", 80).unwrap();
        assert!(plan.complete);
        assert_eq!(plan.picks[2].name, "shop02");
        assert_eq!(plan.picks[2].variant, Some('b'));
        assert_eq!(plan.picks[2].origin, Some((5, 5)));
        assert_eq!(plan.picks[3].name, "labyrinth14");
    }

    #[test]
    fn generator_checks_the_seed_and_distinguishes_unlogged_rooms() {
        let log = "[10-20-30] generating a dungeon from level set 'mine' (seed 17)...\n\
            [10-20-30] LoadMap ./\\maps/shop03.lmp\n\
            [10-20-30] LoadMap ./\\maps/minesecret.lmp\n\
            [10-20-30] Picked level: 2 from 3 possible rooms in submap mine08.lmp at x:4 y:7\n\
            [10-20-30] successfully generated a dungeon with 4 rooms, 3 monsters.";
        let full = layout(log, "mine", 17).unwrap();
        assert!(full.complete);
        let picks = full.picks;
        assert_eq!(
            picks.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
            ["mine00", "minesecret", "shop03", "mine08"]
        );
        assert_eq!(picks[3].variant, Some('b'));
        assert_eq!(picks[3].origin, Some((4, 7)));
        assert!(layout(log, "swamp", 17).is_none());
        assert!(layout(log, "mine", 18).is_none());
        assert!(
            !layout(&log.replace("4 rooms", "5 rooms"), "mine", 17)
                .unwrap()
                .complete
        );
        assert!(layout(&log.replace("4 rooms", "3 rooms"), "mine", 17).is_none());
        assert!(layout(&log.replace("2 from", "4 from"), "mine", 17).is_none());
        assert!(layout(&log.replace("successfully", "pending"), "mine", 17).is_none());
    }
}

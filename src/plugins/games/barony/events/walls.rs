//! Map obstacles and breakable entities are independent in Barony.
use std::collections::{HashMap, HashSet};

use super::lmp::Map;
use super::{Kind, MAX_ENTITIES, Opcode, n};
use crate::client::prelude::ObjectRow;
use serde_json::{Value, json};

type Cell = (u32, u32);

// Object Observer needs stable keys to pin cells. Entity UIDs are signed
// positive 32-bit integers. Wall keys exist only locally, never on the wire.
const CELL_KEY: u64 = 1 << 32;

fn key((x, y): Cell) -> u64 {
    CELL_KEY | (u64::from(x) << 16) | u64::from(y)
}

pub(super) fn is_wall(key: u64) -> bool {
    key >> 32 == 1
}

#[derive(Default)]
struct Tile {
    obstacle: Option<u32>,
    accessible: bool,
    blocked: bool,
    no_dig: Option<bool>,
    built: Option<bool>,
}

#[derive(Default)]
pub(super) struct Walls {
    width: u32,
    height: u32,
    gap: u32,
    disabled: bool,
    tiles: HashMap<Cell, Tile>,
}

impl Walls {
    pub fn configure(&mut self, map: &Map) {
        self.width = map.width;
        self.height = map.height;
        self.gap = map.gap.max(1);
        self.disabled = map.no_dig;
    }

    pub fn contains(&self, x: u32, y: u32) -> bool {
        x < self.width && y < self.height
    }

    pub fn fits(&self, map: &Map, (x, y): Cell) -> bool {
        x.saturating_add(map.width) <= self.width && y.saturating_add(map.height) <= self.height
    }

    pub fn add(&mut self, map: &Map, (ox, oy): Cell, liquids: &HashSet<u32>) {
        if !self.fits(map, (ox, oy)) {
            return;
        }
        for x in 0..map.width {
            for y in 0..map.height {
                let Some(&[floor, wall, _]) = map.tile(x, y) else {
                    continue;
                };
                // 201 is replaced by the selected subroom, not solid rock.
                if wall == 201 || self.tiles.len() >= MAX_ENTITIES {
                    continue;
                }
                let cell = (x + ox, y + oy);
                let tile = self.tiles.entry(cell).or_default();
                if tile.built.is_none() {
                    tile.obstacle = (wall != 0).then_some(wall);
                    tile.accessible = wall == 0 && floor != 0 && !liquids.contains(&floor);
                    tile.blocked = liquids.contains(&wall);
                }
            }
        }
        // Buttons and locks protect their backing obstacle, not the tile
        // containing the switch. 216 explicitly marks its own cell NODIG.
        for marker in &map.records {
            let (dx, dy) = match marker.editor {
                208 | 212 => (-1, 0),
                209 | 213 => (0, -1),
                210 | 214 => (1, 0),
                211 | 215 => (0, 1),
                216 => (0, 0),
                _ => continue,
            };
            let Some(x) = ox.checked_add_signed(marker.x.div_euclid(16) + dx) else {
                continue;
            };
            let Some(y) = oy.checked_add_signed(marker.y.div_euclid(16) + dy) else {
                continue;
            };
            if let Some(tile) = self.tiles.get_mut(&(x, y)) {
                tile.no_dig.get_or_insert(true);
            }
        }
    }

    fn diggable(&self, (x, y): Cell, t: &Tile) -> bool {
        !self.disabled
            && !t.blocked
            && t.no_dig != Some(true)
            && x >= self.gap
            && y >= self.gap
            && x < self.width.saturating_sub(self.gap)
            && y < self.height.saturating_sub(self.gap)
    }

    fn visible(&self, cell: Cell, t: &Tile) -> bool {
        if let Some(built) = t.built {
            return built;
        }
        if t.obstacle.is_none() || !self.diggable(cell, t) {
            return false;
        }
        // List exposed faces. Digging reveals the next row of cells.
        let (x, y) = cell;
        [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
            .iter()
            .any(|c| self.tiles.get(c).is_some_and(|t| t.accessible))
    }

    pub fn rows(&self) -> impl Iterator<Item = ObjectRow> + '_ {
        self.tiles.iter().filter_map(|(&cell, t)| {
            if !self.visible(cell, t) {
                return None;
            }
            let (x, y) = cell;
            let name = if t.built.is_some() {
                "Wall"
            } else {
                "Diggable wall [map]"
            };
            Some(ObjectRow {
                id: key(cell),
                kind: Kind::Wall.group(),
                name: format!("{name} ({x}, {y})"),
                position: Some([x as f32 * 16. + 8., y as f32 * 16. + 8., 0.]),
            })
        })
    }

    pub fn inspect(&self, id: u64) -> Option<Value> {
        let cell = (((id >> 16) & 65535) as u32, (id & 65535) as u32);
        let t = self.tiles.get(&cell)?;
        if !self.visible(cell, t) {
            return None;
        }
        let (x, y) = cell;
        let mut row = json!({"wall_id":id,"object_type":"Wall","object_group":Kind::Wall.group(),
            "tile_x":x,"tile_y":y,"x":x*16+8,"y":y*16+8});
        if t.built.is_some() {
            row["source"] = "WALC".into();
            row["name"] = "Wall".into();
        } else {
            row["name"] = "Diggable wall [map]".into();
            row["source"] = "local_map".into();
            row["confidence"] = "inferred".into();
            row["obstacle_tile"] = json!(t.obstacle);
        }
        if self.width != 0 {
            row["diggable"] = self.diggable(cell, t).into();
        }
        if let Some(no_dig) = t.no_dig {
            row["no_dig"] = no_dig.into();
        }
        Some(row)
    }

    pub fn update(&mut self, op: &str, row: &mut Value) -> bool {
        let Some((x, y)) = n(row, "tile_x").zip(n(row, "tile_y")) else {
            return false;
        };
        let cell = (x as u32, y as u32);
        if x > 65535
            || y > 65535
            || (self.tiles.len() >= MAX_ENTITIES && !self.tiles.contains_key(&cell))
        {
            return false;
        }
        let tile = self.tiles.entry(cell).or_default();
        match op {
            Opcode::MAPT => {
                // In layer 1 (obstacles), bit zero is NODIG. The client
                // applies the remove mask last if both bits are present.
                if n(row, "layer") != Some(1) {
                    return false;
                }
                if n(row, "flags_removed").unwrap_or(0) & 1 != 0 {
                    tile.no_dig = Some(false)
                } else if n(row, "flags_set").unwrap_or(0) & 1 != 0 {
                    tile.no_dig = Some(true)
                } else {
                    return false;
                }
                row["no_dig"] = json!(tile.no_dig);
            }
            Opcode::WALD | Opcode::WACD | Opcode::WALC => {
                // WALC copies the floor into the obstacle layer. WACD
                // also clears the ceiling; neither packet carries a UID.
                let built = op == Opcode::WALC;
                tile.built = Some(built);
                tile.obstacle = None;
                tile.accessible = !built;
                row["ceiling_removed"] = (op == Opcode::WACD).into();
                row["event"] = json!({"type":if built {"wall.created"} else {"wall.destroyed"},"object_type":"wall","confidence":"confirmed"});
            }
            _ => return false,
        }
        row["wall_id"] = key(cell).into();
        row["object_type"] = Kind::Wall.label().into();
        true
    }
}

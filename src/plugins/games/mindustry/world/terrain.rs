use anyhow::{Context, Result, ensure};
use binrw::BinRead;
use serde_json::{Value, json};

use super::World;
use crate::plugins::games::mindustry::fields::Fields;

#[derive(Clone, Copy, Default)]
pub struct Tile {
    pub floor: u16,
    pub overlay: u16,
    pub block: u16,
}

#[derive(Default)]
pub struct Terrain {
    width: u16,
    height: u16,
    tiles: Vec<Tile>,
}

impl Terrain {
    // SaveVersion.writeMap sends two big-endian block IDs and an unsigned count of
    // additional cells. A single floor run can cross a row boundary.
    pub fn read(fields: &mut Fields<'_>, width: u16, height: u16) -> Result<Self> {
        let cells = usize::from(width) * usize::from(height);
        ensure!(
            cells > 0 && cells <= 16_777_216,
            "Map exceeds local tile budget"
        );
        let mut tiles = Vec::new();
        while tiles.len() < cells {
            let floor = u16::read_be(&mut fields.input)?;
            let overlay = u16::read_be(&mut fields.input)?;
            let end = tiles.len() + 1 + usize::from(u8::read_be(&mut fields.input)?);
            ensure!(end <= cells, "Floor run crosses the map boundary");
            tiles.resize(
                end,
                Tile {
                    floor,
                    overlay,
                    block: 0,
                },
            );
        }
        Ok(Self {
            width,
            height,
            tiles,
        })
    }

    pub fn blocks(&mut self, start: u32, end: u32, block: u16) -> Result<()> {
        let run = self
            .tiles
            .get_mut(start as usize..end as usize)
            .context("Block run crosses the map boundary")?;
        for tile in run {
            tile.block = block;
        }
        Ok(())
    }

    // Point2.pack uses the high half for X. Check each axis before flattening so an
    // out-of-range X cannot alias a tile in the next row.
    fn index(&self, pos: u32) -> Option<usize> {
        let (x, y) = ((pos >> 16) as u16, pos as u16);
        (x < self.width && y < self.height)
            .then(|| usize::from(y) * usize::from(self.width) + usize::from(x))
    }

    pub fn block(&self, pos: u32) -> Option<u16> {
        self.index(pos).map(|index| self.tiles[index].block)
    }

    pub fn tile_mut(&mut self, pos: u32) -> Option<&mut Tile> {
        let index = self.index(pos)?;
        self.tiles.get_mut(index)
    }

    // Tile.fillTile* visits columns first and returns at the first invalid position.
    // If Y runs off the map, only the first column is visited. A negative start
    // terminates the call immediately rather than clipping the starting corner.
    pub fn positions(&self, x: i32, y: i32, x2: i32, y2: i32) -> impl Iterator<Item = u32> + use<> {
        let height = i32::from(self.height);
        let columns = if x < 0 || y < 0 || y >= height || y > y2 {
            0
        } else if y2 >= height {
            1
        } else {
            usize::from(self.width)
        };
        let xs = x..=x2.min(i32::from(self.width) - 1);
        let ys = y..=y2.min(height - 1);
        xs.take(columns)
            .flat_map(move |tx| ys.clone().map(move |ty| (tx as u32) << 16 | ty as u32))
    }

    pub fn fill(&mut self, x: i32, y: i32, x2: i32, y2: i32, edit: impl Fn(&mut Tile)) {
        for pos in self.positions(x, y, x2, y2) {
            if let Some(tile) = self.tile_mut(pos) {
                edit(tile);
            }
        }
    }
}

impl World {
    pub fn mining_target(&self, pos: u32) -> Value {
        let mut target = json!({"tile_x":pos >> 16, "tile_y":pos & 0xffff});
        let Some(index) = self.terrain.index(pos) else {
            return target;
        };
        let tile = self.terrain.tiles[index];
        let overlay = self.name(1, tile.overlay);
        let floor = self.name(1, tile.floor);
        let block = self.name(1, tile.block);

        // MinerComp.getMineResult selects Tile.drop on open ground and Tile.wallDrop
        // on walls. Blocks.load has a few exceptions to OreBlock's "ore-<item>" name.
        let (source, resource) = if block == Some("graphitic-wall") {
            (block, Some("graphite"))
        } else if let Some(ore) = overlay.and_then(|name| name.strip_prefix("ore-")) {
            let item = match ore {
                "crystal-thorium" => "thorium",
                _ => ore.strip_prefix("wall-").unwrap_or(ore),
            };
            (overlay, Some(item))
        } else if matches!(floor, Some("sand-floor" | "darksand")) {
            (floor, Some("sand"))
        } else {
            (overlay.filter(|_| tile.overlay != 0).or(floor), None)
        };
        target["terrain"] = json!(source);
        // The stream supplies content names, not an arbitrary mod's itemDrop rules.
        if let Some(name) = resource
            && self
                .content
                .get(&0)
                .is_some_and(|items| items.iter().any(|item| item == name))
        {
            target["resource"] = name.into();
        }
        target
    }
}

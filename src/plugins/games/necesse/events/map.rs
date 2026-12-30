use super::super::{catalog, level::types::TILES, opcodes::Opcode as Op};
use super::types::{Key, Tracker, int, link};
use crate::client::prelude::*;
use serde_json::{Value, json};
use std::collections::HashSet;

// Local subscription radius in 16-tile regions, shared with the UDP join.
// Replaying the observer's movement must discard the exact same old window.
pub(in super::super) const RADIUS: i32 = 2;

pub(super) fn address(v: &Value) -> Option<(i32, i32)> {
    Some((int(&v["region_x"])?, int(&v["region_y"])?))
}

fn cell(v: &Value) -> Option<(i32, i32)> {
    Some((int(&v["tile_x"])?, int(&v["tile_y"])?))
}

fn layer_key(v: &Value) -> Option<Key> {
    let (x, y) = cell(v)?;
    Some(Key::Block(x, y, v["layer"].as_u64().unwrap_or(0) as u8))
}

fn resolve(v: &mut Value, key: &str, names: &[&str]) {
    if let Some(id) = v[format!("{key}_id")].as_u64()
        && let Some(name) = names.get(id as usize)
    {
        v[key] = (*name).into();
    }
}

impl Tracker {
    pub(super) fn outside(&self, (x, y): (i32, i32)) -> bool {
        self.center.is_some_and(|(cx, cy)| {
            cx.abs_diff(x) > RADIUS as u32 || cy.abs_diff(y) > RADIUS as u32
        })
    }

    pub(super) fn move_window(&mut self, v: &mut Value, at: (i32, i32)) {
        if self.center == Some(at) {
            return;
        }
        self.center = Some(at);
        self.leave(v, |entry| {
            entry.row.kind != "Player"
                && entry.region().is_some_and(|(x, y)| {
                    x.abs_diff(at.0) > RADIUS as u32 || y.abs_diff(at.1) > RADIUS as u32
                })
        });
    }

    // A snapshot stores all 256 terrain samples in one region. Materialize
    // individual tile rows on demand, so a fresh window does not bury
    // actors under 6,400 static squares.
    fn initial_tile(&self, x: i32, y: i32) -> Option<Value> {
        let region = &self
            .entry(Key::Region(x.div_euclid(TILES), y.div_euclid(TILES)))?
            .state;
        let width = int(&region["width"])?;
        let col = x.rem_euclid(TILES);
        let row = y.rem_euclid(TILES);
        if col >= width || row >= int(&region["height"])? {
            return None;
        }
        let i = (row * width + col) as usize;
        let mut tile = json!({"tile_id":region["snapshot_tiles"][i],"biome_id":region["snapshot_biomes"][i],
            "player_placed":region["snapshot_placed"][i],"wire_data":region["snapshot_wires"][i]});
        resolve(&mut tile, "tile", catalog::TILE);
        resolve(&mut tile, "biome", catalog::BIOME);
        Some(tile)
    }

    fn terrain(&mut self, op: u16, v: &mut Value, key: Key) {
        let deleted = op == Op::TILE_DESTROYED
            || v["destroyed"] == true
            || matches!(op, Op::CHANGE_OBJECT | Op::CHANGE_OBJECTS) && v["block_id"] == 0
            || op == Op::LOGIC_GATE_UPDATE && v["gate_id"] == u16::MAX;
        if deleted {
            self.retire(key, v, "destroyed");
            return;
        }
        let (field, registry) = match key {
            Key::Tile(..) => ("tile", catalog::TILE),
            Key::Gate(..) => ("gate", catalog::LOGIC_GATE),
            _ => ("block", catalog::OBJECT),
        };
        resolve(v, field, registry);
        // A newly placed object at a reused location starts a fresh history.
        // Changes to a single tile, however, belong to that same map square.
        let id = format!("{field}_id");
        if !matches!(key, Key::Tile(..))
            && let Some(next) = v[&id].as_u64()
            && self
                .entry(key)
                .is_some_and(|e| e.state[&id].as_u64().is_some_and(|prev| prev != next))
        {
            self.replace(v, key);
        }
        let initial = if let Key::Tile(x, y) = key
            && self.entry(key).is_none()
        {
            self.initial_tile(x, y)
        } else {
            None
        };
        let Some(entry) = self.upsert(key, v) else {
            return;
        };
        if let Some(data) = initial {
            entry.update(
                &data,
                &[
                    "tile_id",
                    "tile",
                    "biome_id",
                    "biome",
                    "player_placed",
                    "wire_data",
                ],
            );
            if let Some(name) = data["tile"].as_str() {
                entry.set_name(name);
            }
        }
        if matches!(op, Op::CHANGE_TILE | Op::PLACE_TILE) && !entry.state["tile_id"].is_null() {
            v["previous_tile_id"] = entry.state["tile_id"].clone();
            v["previous_tile"] = entry.state["tile"].clone();
        }
        entry.update(
            v,
            &[
                "layer",
                "rotation",
                "player_placed",
                "by_player",
                "tile_id",
                "tile",
                "block_id",
                "block",
                "gate_id",
                "gate",
                "outputs",
                "wire_data",
                "state",
                "biome_id",
                "biome",
                "users",
                "damage",
                "total_damage",
                "extended_recovery",
            ],
        );
        if let Some(name) = v["name"].as_str() {
            entry.state["custom_name"] = name.into();
            entry.set_name(name);
        } else if entry.state["custom_name"].is_null()
            && let Some(name) = v[field].as_str()
        {
            entry.set_name(name);
        }
        if op == Op::PLACE_TILE {
            entry.state["player_placed"] = true.into();
        }
        if op == Op::OE_INVENTORY_UPDATE {
            entry.state["changed_slots"][v["inventory_slot"].to_string()] = v["stack"].clone();
        }
        entry.describe(v);
    }

    fn snapshot(&mut self, packet: &mut Packet, region: &mut Value, prefix: &str) {
        let Some(at) = address(region) else {
            return;
        };
        if self.outside(at) {
            region["outside_view"] = true.into();
            return;
        }
        let Some(entry) = self.upsert(Key::Region(at.0, at.1), region) else {
            return;
        };
        entry.update(region, &["region_x", "region_y"]);
        entry.update(
            &region["data"],
            &["width", "height", "settlement_uid", "pirate_village"],
        );
        for (field, source) in [
            ("snapshot_tiles", "tile_ids"),
            ("snapshot_biomes", "biome_ids"),
            ("snapshot_placed", "player_tiles"),
            ("snapshot_wires", "wires"),
        ] {
            entry.state[field] = region["data"][source].clone();
        }
        entry.describe(region);
        link(packet, prefix, &format!("{prefix}region_x"));
        let mut occupied = HashSet::new();
        for &layer in catalog::OBJECT_LAYER.iter().chain(["gates"].iter()) {
            for (i, row) in region["data"][layer]
                .as_array_mut()
                .into_iter()
                .flatten()
                .enumerate()
            {
                let (key, wire) = if layer == "gates" {
                    let Some((x, y)) = cell(row) else {
                        continue;
                    };
                    (Key::Gate(x, y), "gate_id")
                } else {
                    let Some(key) = layer_key(row) else {
                        continue;
                    };
                    (key, "block_id")
                };
                occupied.insert(key);
                self.terrain(Op::REGION_DATA, row, key);
                let path = format!("{prefix}data/{layer}/{i}/");
                link(packet, &path, &format!("{path}{wire}"));
            }
        }
        // A refresh replaces the terrain sample without invalidating a
        // pinned tile. Structures missing from the new layer have left.
        let tiles: Vec<_> = self
            .entries
            .values()
            .filter_map(|e| match e.key {
                Key::Tile(x, y) if e.region() == Some(at) => Some((x, y)),
                _ => None,
            })
            .collect();
        let mut rows = Vec::new();
        for (x, y) in tiles {
            let Some(mut sample) = self.initial_tile(x, y) else {
                continue;
            };
            let i = y.rem_euclid(TILES) * int(&region["data"]["width"]).unwrap_or(TILES)
                + x.rem_euclid(TILES);
            sample["index"] = i.into();
            self.terrain(Op::REGION_DATA, &mut sample, Key::Tile(x, y));
            link(
                packet,
                &format!("{prefix}observed_tiles/{}/", rows.len()),
                &format!("{prefix}data/tile_ids/{i}"),
            );
            rows.push(sample);
        }
        if !rows.is_empty() {
            region["observed_tiles"] = rows.into();
        }
        self.leave(region, |e| {
            matches!(e.key, Key::Block(..) | Key::Gate(..))
                && e.region() == Some(at)
                && !occupied.contains(&e.key)
        });
    }

    pub(super) fn regions(&mut self, packet: &mut Packet, op: u16, v: &mut Value) {
        if matches!(op, Op::LEVEL_DATA | Op::REGIONS_DATA) {
            for (i, row) in v["regions"]
                .as_array_mut()
                .into_iter()
                .flatten()
                .enumerate()
            {
                self.snapshot(packet, row, &format!("regions/{i}/"));
            }
        } else if op == Op::REGION_DATA {
            self.snapshot(packet, v, "");
        } else {
            let at: HashSet<_> = address(v)
                .into_iter()
                .chain(
                    v["regions"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(address),
                )
                .collect();
            self.leave(v, |e| {
                e.row.kind != "Player" && e.region().is_some_and(|p| at.contains(&p))
            });
        }
    }

    // DamagedObjectEntity is shared by the tile and all four object
    // layers. Removing that record clears damage without felling the tree.
    fn damage(&mut self, packet: &mut Packet, v: &mut Value, x: i32, y: i32) {
        let mut affected = Vec::new();
        for (index, key) in std::iter::once(Key::Tile(x, y))
            .chain((0..catalog::OBJECT_LAYER.len()).map(|layer| Key::Block(x, y, layer as u8)))
            .enumerate()
        {
            let amount = match index {
                0 => &v["damage"]["tile_damage"],
                1 => &v["damage"]["base_damage"],
                n => &v["damage"]["layer_damage"][n - 2],
            }
            .as_u64()
            .unwrap_or(0);
            let previous = self
                .entry(key)
                .and_then(|e| e.state["total_damage"].as_u64());
            if amount == 0 && previous.unwrap_or(0) == 0 {
                continue;
            }
            if self.entry(key).is_none() {
                self.terrain(Op::DAMAGED_TILE_ENTITY, &mut json!({}), key);
            }
            let Some(entry) = self.entry_mut(key) else {
                continue;
            };
            entry.state["total_damage"] = amount.into();
            entry.state["extended_recovery"] = v["damage"]["extended_recovery"].clone();
            entry.state["last_damage_ms"] = v["damage"]["last_damage_ms"].clone();
            if affected.is_empty() {
                entry.describe(v);
                link(packet, "", "tile_x");
            }
            let mut row = json!({"total_damage":amount});
            entry.describe(&mut row);
            link(packet, &format!("affected/{}/", affected.len()), "tile_x");
            affected.push(row);
        }
        if !affected.is_empty() {
            v["affected"] = affected.into();
        }
    }

    pub(super) fn map_change(&mut self, packet: &mut Packet, op: u16, v: &mut Value) {
        let Some((x, y)) = cell(v) else {
            return;
        };
        if self.outside((x.div_euclid(TILES), y.div_euclid(TILES))) {
            v["outside_view"] = true.into();
            return;
        }
        if matches!(op, Op::DAMAGED_TILE_REMOVED | Op::DAMAGED_TILE_ENTITY) {
            self.damage(packet, v, x, y);
            return;
        }
        if op == Op::CHANGE_OBJECTS {
            let mut rows = Vec::new();
            for layer in 0..catalog::OBJECT_LAYER.len() {
                let id = &v["block_ids"][layer];
                let key = Key::Block(x, y, layer as u8);
                if id == 0 && self.entry(key).is_none() {
                    continue;
                }
                let mut row = json!({"tile_x":x,"tile_y":y,"layer":layer,"block_id":id,
                    "rotation":v["rotations"][layer],"player_placed":v["player_placed"][layer]});
                self.terrain(op, &mut row, key);
                link(
                    packet,
                    &format!("layers/{}/", rows.len()),
                    &format!("block_ids/{layer}"),
                );
                rows.push(row);
            }
            v["layers"] = rows.into();
            return;
        }
        let key = match op {
            Op::TILE_DESTROYED if v["is_tile"] == true => Key::Tile(x, y),
            Op::TILE_DAMAGE
            | Op::CHANGE_TILE
            | Op::PLACE_TILE
            | Op::CHANGE_WIRE
            | Op::CHANGE_BIOME => Key::Tile(x, y),
            Op::LOGIC_GATE_UPDATE | Op::LOGIC_GATE_OUTPUT_UPDATE | Op::PLACE_LOGIC_GATE => {
                Key::Gate(x, y)
            }
            _ => Key::Block(x, y, v["layer"].as_u64().unwrap_or(0) as u8),
        };
        self.terrain(op, v, key);
        if v["object_id"].is_u64() {
            link(packet, "", "tile_x");
        }
        self.related(packet, v, "player", "slot");
        self.related(packet, v, "user", "mob_uid");
    }
}

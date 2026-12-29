use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

use super::Terrain;
use crate::plugins::games::mindustry::payload::Drops;

#[derive(Default)]
pub struct World {
    // Most recently observed wave, absent until a world or state snapshot provides it.
    pub wave: Option<i32>,
    // Mining targets are tile references. The unit snapshot has no ore ID of its own.
    pub terrain: Terrain,
    // NetworkIO.writeWorld assigns the observer a player ID. Only its team may be queried.
    pub player_id: Option<u32>,
    // NetClient.removed is scoped to the current map. An unreliable packet may
    // still mention a sync ID after the reliable removal has already arrived.
    pub retired: BTreeSet<u32>,
    // Drop attempts awaiting a new carrier or building snapshot on this map.
    pub drops: Drops,
    // Index centers once. State snapshots arrive even on maps with thousands of buildings.
    pub cores: BTreeSet<u64>,
    pub logistics: BTreeSet<u64>,
    // Local observer records keyed by stable object identity, including packed building
    // positions.
    pub objects: BTreeMap<u64, Value>,
    // Server-provided name tables keyed first by ContentType, then by numeric ID.
    pub content: BTreeMap<u8, Vec<String>>,
}

impl World {
    pub fn name(&self, kind: u8, id: u16) -> Option<&str> {
        self.content
            .get(&kind)?
            .get(usize::from(id))
            .map(String::as_str)
    }
}

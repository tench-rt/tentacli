use binrw::BinRead;
use serde::Serialize;
use serde_json::Value;

use crate::client::prelude::*;
use crate::plugins::games::windward::{data::Data, fields::Text, objects::World};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
pub(crate) struct Profile {
    // TNet.Player.id belongs to the TCP session. It is not the UID
    // assigned separately to Prefabs/Player or the player's ship.
    pub player_id: i32,
    pub nickname: Text,
    pub data: Data,
}

impl Profile {
    pub fn observe(&self, world: &mut World, row: &mut Value) {
        observe(world, self.player_id, row);
    }
}

pub(super) fn observe(world: &mut World, id: i32, row: &mut Value) {
    // GamePlayer.isObserver and shipName read direct children of the
    // Version node. Keep repeated nodes in the packet in wire order.
    // SyncPlayerData replaces the entire node. Get<bool> returns false
    // when an observer flag is absent from the replacement profile.
    row["observer"] = false.into();
    if let Some(children) = row["data"]["children"].as_array() {
        let mut state = Vec::new();
        for child in children {
            if let Some(key @ ("observer" | "ship" | "anon")) = child["name"].as_str() {
                state.push((key.to_owned(), child["value"].clone()));
            }
        }
        for (key, value) in state {
            row[key] = value;
        }
    }
    world.player(id, row);
}

use binrw::{BinRead, BinWrite};
use serde::Serialize;
use serde_json::Value;

use crate::client::prelude::*;
use crate::plugins::games::windward::{data::Data, fields::Text, objects::World};

// MyPlayer.isObserver reads the boolean child of the Version node.
// Login advertises the role before any channel roster is sent. Once the
// world seed and team are known, SyncPlayerData replaces the entire node.
#[derive(BinWrite, Serialize, FieldsMetadata)]
pub(crate) struct Version {
    root_type: u8,
    root_name: Text,
    value_type: u8,
    version: i32,
    children: u8,
    key: Text,
    flag_type: u8,
    observer: u8,
    leaf_children: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    character: Option<Character>,
}

// GamePlayer.shipPrefab reads "ship" at the root. GamePlayer.worldData
// reads Worlds/<decimal seed>/faction. Nested DataNodes have no type
// prefix. Branches without a value send tag 0 before their child count.
#[derive(BinWrite, Serialize, FieldsMetadata)]
struct Character {
    ship_key: Text,
    ship_type: u8,
    ship: Text,
    ship_children: u8,
    worlds: Text,
    worlds_type: u8,
    world_count: u8,
    seed: Text,
    world_type: u8,
    world_children: u8,
    faction_key: Text,
    faction_type: u8,
    faction: i32,
    faction_children: u8,
}

impl Version {
    pub(crate) fn login(observer: bool) -> Self {
        Self {
            root_type: 14, // TNet DataNode
            root_name: Text("Version".into()),
            value_type: 4,    // Int32
            version: 1706170, // GameConfig.version in Steam build 1897873
            children: 1,
            key: Text("observer".into()),
            flag_type: 1, // Boolean
            observer: observer.into(),
            leaf_children: 0,
            character: None,
        }
    }

    pub(super) fn player(seed: i32, faction: i32) -> Self {
        Self {
            children: 3,
            character: Some(Character {
                ship_key: Text("ship".into()),
                ship_type: 7,
                ship: Text("Sloop".into()),
                ship_children: 0,
                worlds: Text("Worlds".into()),
                worlds_type: 0,
                world_count: 1,
                seed: Text(seed.to_string()),
                world_type: 0,
                world_children: 1,
                faction_key: Text("faction".into()),
                faction_type: 4,
                faction,
                faction_children: 0,
            }),
            ..Self::login(false)
        }
    }
}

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

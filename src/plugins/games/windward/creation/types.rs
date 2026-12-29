use serde_json::Value;

use crate::plugins::games::windward::{
    calls,
    objects::{Key, World},
};

pub(super) fn player_ship(world: &mut World, row: &mut Value) {
    if let Some(owner) = row["creator_id"].as_i64() {
        let player = Key::Player(owner as i32);
        row["owner_id"] = owner.into();
        if world.local == Some(owner as i32) {
            row["local"] = true.into();
        }
        row["uses_captain_name"] = true.into();
        if let Some(name) = world.name(player) {
            row["unit_name"] = name.into();
        }
        world.participant(player, row);
    }
    calls::spawn(world, row, "Ship");
}

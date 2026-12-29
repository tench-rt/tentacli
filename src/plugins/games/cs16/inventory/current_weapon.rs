use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

// The active HUD weapon uses a signed magazine count. -1 denotes no magazine.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    active: u8,
    weapon_id: u8,
    magazine: i8,
}

command_handler!(|d, _s, game| {
    let msg = d.read::<Incoming>()?;
    let mut row = serde_json::to_value(&msg)?;
    row["weapon"] = json!(game.weapons.get(&msg.weapon_id));
    Ok(row)
});

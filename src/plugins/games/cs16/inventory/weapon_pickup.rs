use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

// The byte refers to the current map’s WeaponList catalog.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    weapon_id: u8,
}

command_handler!(|d, _s, game| {
    let msg = d.read::<Incoming>()?;
    Ok(json!({"weapon_id":msg.weapon_id,"weapon":game.weapons.get(&msg.weapon_id)}))
});

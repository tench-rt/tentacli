use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::goldsrc::stream::Text;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// The sign-on weapon catalog links ammo indexes to HUD slots. -1
// means no ammo pool. These records are definitions, not pickups.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    name: Text,
    primary_ammo: i8,
    primary_max: u8,
    secondary_ammo: i8,
    secondary_max: u8,
    slot: u8,
    slot_position: u8,
    weapon_id: u8,
    flags: u8,
}

command_handler!(|d, _s, game| {
    let weapon = d.read::<Incoming>()?;
    std::sync::Arc::make_mut(&mut game.weapons).insert(weapon.weapon_id, weapon.name.string());
    Ok(serde_json::to_value(weapon)?)
});

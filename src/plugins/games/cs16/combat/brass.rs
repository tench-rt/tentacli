use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

// EjectBrass in ReGameDLL weapons.cpp sends the CS 1.6 TE_MODEL
// layout with an extra left vector. WRITE_COORD scales world positions
// and velocity (map units per second) by eight. WRITE_ANGLE encodes one
// turn in a byte. Lifetime is in tenths of a second. The last byte is
// the source edict, while model_index selects a precached shell model.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    effect: u8,
    origin: [i16; 3],
    left: [i16; 3],
    velocity: [i16; 3],
    rotation: u8,
    model_index: u16,
    sound_type: u8,
    lifetime: u8,
    entity_id: u8,
}

command_handler!(|d, s| {
    let msg = d.read::<Incoming>()?;
    let mut row = serde_json::to_value(&msg)?;
    row["position"] = json!(msg.origin.map(|c| f32::from(c) / 8.0));
    row["velocity_per_second"] = json!(msg.velocity.map(|c| f32::from(c) / 8.0));
    row["rotation_degrees"] = json!(f32::from(msg.rotation) * 360.0 / 256.0);
    row["model"] = json!(s.models.get(&msg.model_index));
    Ok(row)
});

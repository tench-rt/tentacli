use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

// Static sound locations are signed eighths of a map unit. Attenuation uses 1/64 steps.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    origin: [i16; 3],
    sample: u16,
    volume: u8,
    attenuation: u8,
    entity_id: u16,
    pitch: u8,
    flags: u8,
}

command_handler!(|d, s| {
    let msg = d.read::<Incoming>()?;
    let mut row = serde_json::to_value(&msg)?;
    row["sound"] = json!(s.sounds.get(&msg.sample));
    row["kind"] = json!(s.kind(msg.entity_id));
    Ok(row)
});

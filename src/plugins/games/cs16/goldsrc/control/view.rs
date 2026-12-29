use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// Entity number of the camera target, one-based for a player.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    entity_id: u16,
}

command_handler!(|d, s| {
    let msg = d.read::<Incoming>()?;
    let mut row = serde_json::to_value(&msg)?;
    s.identify(msg.entity_id, &mut row);
    Ok(row)
});

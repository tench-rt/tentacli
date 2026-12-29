use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

// Voice data uses a zero-based speaker slot and an explicit byte count.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    slot: u8,
    size: u16,
}

command_handler!(|d, _s| {
    let msg = d.read::<Incoming>()?;
    let voice = d.raw("encoded", msg.size as usize)?;
    Ok(
        json!({"slot":msg.slot,"player_id":u16::from(msg.slot)+1,"kind":"Player","size":msg.size,"encoded":voice}),
    )
});

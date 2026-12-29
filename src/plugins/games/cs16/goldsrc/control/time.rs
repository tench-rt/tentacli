use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use anyhow::ensure;
use binrw::BinRead;
use serde::Serialize;

// Server time in seconds is the reference for delta time windows.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    seconds: f32,
}

command_handler!(|d, s| {
    let msg = d.read::<Incoming>()?;
    ensure!(msg.seconds.is_finite(), "Invalid server time");
    s.time = msg.seconds;
    Ok(serde_json::to_value(msg)?)
});

use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// The count is the size of the final visible set, including unchanged entries.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    count: u16,
}

command_handler!(|d, s| {
    let msg = d.read::<Incoming>()?;
    super::types::snapshot(d, s, msg.count, None)
});

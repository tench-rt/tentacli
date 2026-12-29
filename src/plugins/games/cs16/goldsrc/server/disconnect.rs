use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::goldsrc::stream::Text;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// Server::ParseDisconnect carries a NUL-terminated reason.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    reason: Text,
}

command_handler!(|d, s| {
    let msg = d.value::<Incoming>()?;
    s.response.disconnect = true;
    Ok(msg)
});

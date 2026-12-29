use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// Legacy soundtrack track numbers carried during sign-on.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    track: u8,
    loop_track: u8,
}

command_handler!(Incoming);

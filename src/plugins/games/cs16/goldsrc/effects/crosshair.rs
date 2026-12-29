use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// Signed pitch and yaw offsets in fifths of a degree.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    pitch: i8,
    yaw: i8,
}

command_handler!(Incoming);

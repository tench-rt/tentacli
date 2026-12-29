use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// 16-bit fractions of a full turn around the right, up and forward axes.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    pitch: u16,
    yaw: u16,
    roll: u16,
}

command_handler!(Incoming);

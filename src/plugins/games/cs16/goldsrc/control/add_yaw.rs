use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// The server adds this fraction of a turn around the vertical axis.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    yaw: i16,
}

command_handler!(Incoming);

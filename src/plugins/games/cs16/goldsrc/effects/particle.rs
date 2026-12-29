use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// Signed position components in eighths of a unit, direction components in sixteenths.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    origin: [i16; 3],
    direction: [i8; 3],
    count: u8,
    color: u8,
}

command_handler!(Incoming);

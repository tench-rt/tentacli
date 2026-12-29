use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// Duration and hold in 1/4096 seconds followed by fade mode bits and RGBA.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    duration: u16,
    hold: u16,
    flags: u16,
    rgba: [u8; 4],
}

command_handler!(Incoming);

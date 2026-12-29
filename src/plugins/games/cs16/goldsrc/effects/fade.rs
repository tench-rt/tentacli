use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// The volume percentage is followed by hold, fade-out and fade-in intervals in seconds.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    volume: u8,
    hold: u8,
    fade_out: u8,
    fade_in: u8,
}

command_handler!(Incoming);

use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// Reload cue volume and weapon sound selector. No audio is played.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    volume: u8,
    sound_selector: u8,
}

command_handler!(Incoming);

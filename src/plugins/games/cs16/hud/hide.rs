use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// HUD visibility mask. Bit 0 hides weapons, bit 2 hides all HUD elements.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    flags: u8,
}

command_handler!(Incoming);

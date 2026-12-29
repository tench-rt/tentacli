use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// Legacy Battery carries the armor value in CS. FlashBat tracks flashlight charge.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    armor: i16,
}

command_handler!(Incoming);

use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// Number of times the HUD flashes the balance when funds are insufficient.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    flashes: u8,
}

command_handler!(Incoming);

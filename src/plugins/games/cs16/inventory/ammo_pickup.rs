use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// This HUD notification is an increment, not a new total.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    pool: u8,
    amount: u8,
}

command_handler!(Incoming);

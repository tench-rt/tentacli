use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// Amplitude and duration have 12 fractional bits. Frequency has 8.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    amplitude: u16,
    duration: u16,
    frequency: u16,
}

command_handler!(Incoming);

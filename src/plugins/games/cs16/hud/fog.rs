use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// The DLL writes the density as four little-endian bytes of an IEEE float.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    rgb: [u8; 3],
    density: f32,
}

command_handler!(Incoming);

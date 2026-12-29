use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::goldsrc::stream::Text;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// The key mask selects available options. -1 leaves the menu open indefinitely.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    keys: u16,
    seconds: i8,
    more: u8,
    text: Text,
}

command_handler!(Incoming);

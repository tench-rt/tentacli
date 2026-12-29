use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::goldsrc::stream::Text;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// ShowVGUIMenu prefixes the ShowMenu payload with the menu number.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    menu: u8,
    keys: u16,
    seconds: i8,
    more: u8,
    text: Text,
}

command_handler!(Incoming);

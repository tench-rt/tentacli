use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::goldsrc::stream::Text;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// UTIL_ShowMessage sends a localization key followed by a byte
// which selects the hint channel when set.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    text: Text,
    is_hint: u8,
}

command_handler!(Incoming);

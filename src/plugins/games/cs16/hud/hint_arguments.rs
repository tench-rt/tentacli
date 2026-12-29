use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::goldsrc::stream::Text;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// UTIL_ShowMessage prefixes the NUL-terminated localization
// arguments with a single unsigned count after the hint flag.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    text: Text,
    is_hint: u8,
    count: u8,
    #[br(count=count)]
    arguments: Vec<Text>,
}

command_handler!(Incoming);

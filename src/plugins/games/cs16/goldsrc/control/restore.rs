use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::goldsrc::stream::Text;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// Saved games carry a list of linked maps. There is no local save to restore.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    save: Text,
    map_count: u8,
    #[br(count=map_count)]
    maps: Vec<Text>,
}

command_handler!(Incoming);

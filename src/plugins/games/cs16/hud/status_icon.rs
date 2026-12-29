use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::goldsrc::stream::Text;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// Mode 0 removes the icon without RGB. Modes 1 and 2 show it, steady or flashing.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    mode: u8,
    icon: Text,
    #[br(if(mode != 0))]
    rgb: Option<[u8; 3]>,
}

command_handler!(Incoming);

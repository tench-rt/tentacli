use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::goldsrc::stream::Text;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// The optional FastDL URL is metadata only. Never fetch server-supplied URLs.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    url: Text,
}

command_handler!(Incoming);

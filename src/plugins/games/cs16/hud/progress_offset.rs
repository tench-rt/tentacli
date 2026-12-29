use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// SetProgressBarTime2 includes the completed percentage after the duration.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    seconds: i16,
    percent: i16,
}

command_handler!(Incoming);

use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// CBasePlayer::AddAccount sends the dollar balance and whether to animate the change.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    dollars: i32,
    track_change: u8,
}

command_handler!(Incoming);

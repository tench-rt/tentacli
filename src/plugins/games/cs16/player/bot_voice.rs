use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// Bot speech indicator. The first byte toggles the voice icon, the second identifies the speaker.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    speaking: u8,
    player_id: u8,
}

command_handler!(Incoming);

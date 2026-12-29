use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// CBasePlayer::SendWeatherInfo uses 1 for rain and 2 for snow.
// Any additional weather values are mod-defined.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    weather: u8,
}

command_handler!(Incoming);

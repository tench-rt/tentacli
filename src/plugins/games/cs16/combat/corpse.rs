use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::goldsrc::stream::Text;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// CBasePlayer::SpawnClientSideCorpse uses 1/128 map units, then pitch,
// yaw and roll in eighths of a degree and a centisecond animation offset.
// The last byte links the model to the dead player's slot.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    model: Text,
    origin: [i32; 3],
    angles: [i16; 3],
    time_offset_cs: i32,
    sequence: u8,
    body: u8,
    team_index: u8,
    player_id: u8,
}

command_handler!(Incoming);

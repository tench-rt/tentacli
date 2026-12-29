use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::goldsrc::stream::Text;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// SV_SendServerinfo advertises the fallback game directory and sv_cheats.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    fallback: Text,
    cheats_allowed: u8,
}

command_handler!(Incoming);

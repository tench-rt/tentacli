use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// CVoiceGameMgr::UpdateMasks sends a pair of 32-bit masks for the 32
// player slots. Bit zero denotes player one. A rules bit permits hearing
// that player, while a mute bit blocks voice locally.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    audible: u32,
    muted: u32,
}

command_handler!(Incoming);

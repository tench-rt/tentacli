use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// CBasePlayer::SendItemStatus sets bit 0 for night vision and bit 1 for a defuse kit.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    flags: u8,
}

command_handler!(Incoming);

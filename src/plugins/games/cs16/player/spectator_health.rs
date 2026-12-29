use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// Spectator HUD health is followed by the target slot, unlike HealthInfo.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    health: u8,
    player_id: u8,
}

command_handler!(Incoming);

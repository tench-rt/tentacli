use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// The first byte is the player being observed, the second toggles their
// spectator status. TeamInfo remains the source of membership.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    player_id: u8,
    spectator: u8,
}

command_handler!(Incoming);

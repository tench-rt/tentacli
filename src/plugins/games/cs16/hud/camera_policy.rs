use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// Server spectator restrictions and fade-to-black setting.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    force_camera: u8,
    force_chase_cam: u8,
    fade_to_black: u8,
}

command_handler!(Incoming);

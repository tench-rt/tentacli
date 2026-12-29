use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// HUD damage to armor and health, damage-type mask and source in eighths of a map unit.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    armor: u8,
    health: u8,
    damage_bits: u32,
    source: [i16; 3],
}

command_handler!(Incoming);

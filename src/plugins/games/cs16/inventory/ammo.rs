use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// AmmoX sets the current reserve in a WeaponList ammo pool.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    pool: u8,
    reserve: u8,
}

command_handler!(Incoming);

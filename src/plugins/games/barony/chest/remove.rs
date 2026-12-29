use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Outgoing {
    player: u8,
    item_type: u32,
    status: u32,
    beatitude: i32,
    count: u32,
    appearance: u32,
    identified: u8,
    // net.cpp reads the void chest flag at byte 27 and skips byte 26.
    reserved: u8,
    void_chest: u8,
}

pub(super) fn inspect(packet: &mut Packet) -> anyhow::Result<()> {
    frame::unpack(packet, Outgoing::unpack)?;
    Ok(())
}

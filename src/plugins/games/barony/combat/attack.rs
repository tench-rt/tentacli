use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Outgoing {
    player: u8,
    pose: u8,
    charge: u8,
    weapon: u32,
    appearance: u32,
}

pub(super) fn inspect(packet: &mut Packet) -> anyhow::Result<()> {
    frame::unpack(packet, Outgoing::unpack)?;
    Ok(())
}

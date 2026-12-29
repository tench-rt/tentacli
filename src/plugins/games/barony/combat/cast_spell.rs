use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;
use crate::plugins::games::barony::fields::Fixed;
use crate::plugins::games::barony::frame;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Outgoing {
    player: u8,
    spell: u32,
    spellbook: u8,
}

// The extended SPEL includes positions in 1/256 world units and a target.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct TargetedCast {
    player: u8,
    spell: u32,
    spellbook: u8,
    caster_x: Fixed<i32, 256>,
    caster_y: Fixed<i32, 256>,
    target_x: Fixed<i32, 256>,
    target_y: Fixed<i32, 256>,
    target_uid: u32,
    wall_direction: u8,
    optional_data: u8,
    overcharge: u8,
}

pub(super) fn inspect(packet: &mut Packet) -> anyhow::Result<()> {
    frame::unpack(packet, |body| {
        if body.content.body.len() == 6 {
            Outgoing::unpack(body).map(drop)
        } else {
            TargetedCast::unpack(body).map(drop)
        }
    })?;
    Ok(())
}

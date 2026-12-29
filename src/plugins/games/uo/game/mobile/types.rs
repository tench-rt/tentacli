use anyhow::Result;
use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::opcodes::Opcode;
use crate::plugins::games::uo::protocol::{self, Fields, layout};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Mobile {
    // Serial of the affected mobile, a player or creature. Its body ID may change while this
    // serial stays the same.
    serial: u32,
    // Body ID selects the mobile model and its animation set.
    body: u16,
    // Map X/Y in tiles, followed by signed Z elevation.
    x: u16,
    y: u16,
    z: i8,
    // Bits 0..2 select the compass heading (0 north, clockwise). Bit 7 is the running flag.
    direction: u8,
    // Palette selector from hues.mul. Zero keeps the original artwork colors.
    hue: u16,
    // Mobile flags. 0x01 paralyzed, 0x02 female, 0x04 flying (poisoned before 7.0), 0x08
    // yellow bar, 0x10 ignore mobiles, 0x40 war mode, 0x80 hidden.
    flags: u8,
    // Relationship to the viewer, used to color the name. For example, 1 = innocent, 2 =
    // ally, 5 = enemy, 6 = murderer.
    notoriety: u8,
}

pub(super) fn equipment(packet: &mut Packet, config: &Config) -> anyhow::Result<()> {
    protocol::read(packet, |f, opcode| mobile(f, opcode, config.game.version))
}

fn mobile(f: &mut Fields, opcode: u8, version: [u8; 4]) -> Result<()> {
    layout!(
        f,
        serial: u32,
        body: u16,
        x: u16,
        y: u16,
        z: i8,
        direction: u8,
        hue: u16,
        flags: u8,
        notoriety: u8
    );
    if opcode != Opcode::MOBILE_INCOMING {
        f.bytes("extra", 6)?;
    }
    f.until_zero("equipment", 4, |f| {
        f.u32("serial")?;
        let start = f.position();
        let graphic = f.u16("graphic")?;
        f.u8("layer")?;
        if version >= [7, 0, 33, 1] || graphic & 0x8000 != 0 {
            f.u16("hue")?;
        }
        if version < [7, 0, 33, 1] {
            // Older clients use the high bit for the optional hue.
            f.derived("graphic", graphic & 0x7FFF);
            f.bits("graphic", start, 1..16);
        }
        Ok(())
    })
}

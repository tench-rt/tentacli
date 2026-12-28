use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::opcodes::Opcode;
use crate::plugins::games::uo::protocol::{self, Fields, Text, layout};

use super::processors::{Decode, Object};

pub(super) fn handler(opcode: u8) -> Option<Decode> {
    Some(Decode(match opcode {
        Opcode::ATTACK_TARGET => |packet, _| Object::unpack(packet).map(drop),
        Opcode::WAR_MODE => |packet, _| WarMode::unpack(packet).map(drop),
        Opcode::DAMAGE => |packet, _| Damage::unpack(packet).map(drop),
        Opcode::BLOOD | Opcode::ATTACK_ACCEPTED => layout!(serial: u32),
        Opcode::SWING => layout!(reserved: u8, attacker: u32, defender: u32),
        Opcode::ATTACK_ENDED => attack_ended,
        Opcode::DEATH_ANIMATION => layout!(serial: u32, corpse: u32, reserved: u32),
        Opcode::BUFF => |packet, _| protocol::read(packet, |f, _| buff(f)),
        Opcode::DEATH_STATUS => protocol::inspect,
        _ => return None,
    }))
}

fn attack_ended(packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
    protocol::read(packet, |f, _| {
        if f.has("owner") {
            f.u32("owner")?;
            let count = f.u8("count")?;
            f.list("pets", count.into(), |f| {
                layout!(f, serial: u32, flags: mask(1, &[]));
                Ok(())
            })?;
        }
        Ok(())
    })
}

fn buff(f: &mut Fields) -> anyhow::Result<()> {
    layout!(f, serial: u32, icon: u16);
    let count = f.u16("count")?;
    if count == 0 {
        if f.has("source") {
            f.u32("source")?;
        }
        return Ok(());
    }
    f.list("effects", count.into(), |f| {
        layout!(
            f,
            source: u16,
            reserved: u16,
            icon: u16,
            queue_index: u16,
            flags: mask(4, &[]),
            duration_seconds: u16,
            padding: skip(3),
            title: u32,
            description: u32,
            extra: u32
        );
        for key in [
            "title_arguments",
            "description_arguments",
            "extra_arguments",
        ] {
            // ServUO pub57 omits the third argument block on single buffs.
            if key == "extra_arguments" && count == 1 && f.rest().is_empty() {
                break;
            }
            if f.bool_field(&format!("{key}_present"), 2)? != 0 {
                anyhow::ensure!(f.rest().len() >= 2, "Missing buff arguments");
                if key == "title_arguments" && f.rest().starts_with(&[0, 0]) {
                    f.u16("separator")?;
                }
                f.terminated(key, Text::Little)?;
            }
        }
        Ok(())
    })
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct WarMode {
    enabled: u8,
    reserved: [u8; 3],
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Damage {
    serial: u32,
    amount: u16,
}

use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::opcodes::Opcode;
use crate::plugins::games::uo::protocol::{self, layout, messages};

use super::processors::Decode;

pub(super) fn handler(opcode: u8) -> Option<Decode> {
    Some(Decode(match opcode {
        Opcode::LOGIN_CONFIRM => |packet, _| LoginConfirm::unpack(packet).map(drop),
        Opcode::DELETE_CHARACTER_ERROR => layout!(reason: u8),
        Opcode::CHANGE_CHARACTER | Opcode::CHARACTER_LIST_UPDATE => character_slots,
        Opcode::PAPERDOLL => layout!(serial: u32, title: fixed(60), flags: u8),
        Opcode::CHARACTER_TRANSFER => {
            |packet, _| protocol::read(packet, |f, _| messages::transfer(f))
        }
        Opcode::CHARACTER_PROFILE
        | Opcode::ACCOUNT_ID
        | Opcode::PAPERDOLL_OLD
        | Opcode::CHANGE_PASSWORD
        | Opcode::NOTIFY_FRIEND
        | Opcode::USE_KEY => protocol::inspect,
        _ => return None,
    }))
}

fn character_slots(packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
    protocol::read(packet, |f, opcode| {
        f.u8("count")?;
        if opcode == Opcode::CHANGE_CHARACTER {
            f.u8("reserved")?;
        }
        // Some shards return the occupied count followed by all slots.
        f.records("slots", 60, |f| {
            layout!(f, name: fixed(30), password: secret(30));
            Ok(())
        })?;
        Ok(())
    })
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct LoginConfirm {
    serial: u32,
    reserved: u32,
    body: u16,
    x: u16,
    y: u16,
    z: i16,
    direction: u8,
    unknown: u8,
    #[serde(flatten)]
    skip: crate::plugins::games::uo::fields::Skip<4>,
    map_x: u16,
    map_y: u16,
    map_width: u16,
    map_height: u16,
    #[serde(flatten)]
    skip2: crate::plugins::games::uo::fields::Skip<6>,
}

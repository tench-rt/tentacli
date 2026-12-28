use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;
use crate::plugins::games::uo::opcodes::Opcode;
use crate::plugins::games::uo::protocol::{self, layout};

use super::processors::Decode;

pub(super) fn handler(opcode: u8) -> Option<Decode> {
    Some(Decode(match opcode {
        Opcode::GAME_TIME => |packet, _| GameTime::unpack(packet).map(drop),
        Opcode::SEASON => |packet, _| Season::unpack(packet).map(drop),
        Opcode::GLOBAL_LIGHT => |packet, _| Light::unpack(packet).map(drop),
        Opcode::PERSONAL_LIGHT => |packet, _| PersonalLight::unpack(packet).map(drop),
        Opcode::SERVER_CHANGE => |packet, _| ServerChange::unpack(packet).map(drop),
        Opcode::ENABLE_INVALID_MAP => |packet, _| protocol::read(packet, |_, _| Ok(())),
        Opcode::WEATHER => layout!(kind: u8, intensity: u8, temperature: i8),
        Opcode::INVALID_MAP => protocol::inspect,
        _ => return None,
    }))
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct GameTime {
    hour: u8,
    minute: u8,
    second: u8,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Season {
    season: u8,
    play_sound: u8,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Light {
    level: u8,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct PersonalLight {
    serial: u32,
    level: u8,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct ServerChange {
    x: u16,
    y: u16,
    z: i16,
    reserved: u8,
    map_x: u16,
    map_y: u16,
    map_width: u16,
    map_height: u16,
}

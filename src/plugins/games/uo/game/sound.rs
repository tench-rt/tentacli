use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;
use crate::plugins::games::uo::opcodes::Opcode;

use super::processors::Decode;

pub(super) fn handler(opcode: u8) -> Option<Decode> {
    Some(Decode(match opcode {
        Opcode::PLAY_MUSIC => |packet, _| PlayMusic::unpack(packet).map(drop),
        Opcode::PLAY_SOUND => |packet, _| PlaySound::unpack(packet).map(drop),
        _ => return None,
    }))
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct PlayMusic {
    track: i16,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct PlaySound {
    playback_mode: u8,
    sound: u16,
    volume: u16,
    x: u16,
    y: u16,
    z: i16,
}

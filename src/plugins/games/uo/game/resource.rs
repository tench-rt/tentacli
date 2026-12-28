use crate::plugins::games::uo::{opcodes::Opcode, protocol};

use super::processors::Decode;

// The editor transfers resource blobs separately from object updates.
pub(super) fn handler(opcode: u8) -> Option<Decode> {
    match opcode {
        Opcode::ADD_RESOURCE
        | Opcode::RESOURCE_TILE_DATA
        | Opcode::RESOURCE_VERSIONS
        | Opcode::UPDATE_STATICS
        | Opcode::UPDATE_TERRAIN
        | Opcode::UPDATE_TERRAIN_DATA
        | Opcode::UPDATE_ART
        | Opcode::UPDATE_ANIMATION
        | Opcode::UPDATE_HUES
        | Opcode::NEW_ART
        | Opcode::NEW_TERRAIN
        | Opcode::NEW_ANIMATION
        | Opcode::NEW_HUES
        | Opcode::DELETE_ART
        | Opcode::RESOURCE_QUERY
        | Opcode::RESOURCE_DATA
        | Opcode::SEND_RESOURCES => Some(Decode(protocol::inspect)),
        _ => None,
    }
}

use crate::plugins::games::uo::{opcodes::Opcode, protocol};

use super::processors::Decode;

// Classic editor traffic can appear in captures. These handlers only inspect it.
pub(super) fn handler(opcode: u8) -> Option<Decode> {
    match opcode {
        Opcode::EDIT_OBJECT
        | Opcode::EDIT_TILE_DATA
        | Opcode::EDIT_NPC_DATA
        | Opcode::EDIT_TEMPLATE_DATA
        | Opcode::EDIT_HUE_DATA
        | Opcode::CHANGE_ELEVATION
        | Opcode::ADD_SCRIPT
        | Opcode::EDIT_NPC_SPEECH
        | Opcode::MOVE_OBJECT
        | Opcode::REMOVE_FROM_GROUP
        | Opcode::SCRIPT_NAMES
        | Opcode::EDIT_SCRIPT
        | Opcode::UPDATE_REGIONS
        | Opcode::NEW_REGION
        | Opcode::SERVER_LISTING
        | Opcode::SERVER_LIST_ADD
        | Opcode::SERVER_LIST_REMOVE
        | Opcode::DELETE_STATIC
        | Opcode::MOVE_STATIC
        | Opcode::LOAD_AREA
        | Opcode::LOAD_AREA_REQUEST
        | Opcode::SIMPED
        | Opcode::ATTACH_SCRIPT
        | Opcode::GOD_VIEW_QUERY
        | Opcode::GOD_VIEW_DATA
        | Opcode::MOVE_CHARACTER
        | Opcode::TRIGGER_EDIT
        | Opcode::TARGET_OBJECT_LIST => Some(Decode(protocol::inspect)),
        _ => None,
    }
}

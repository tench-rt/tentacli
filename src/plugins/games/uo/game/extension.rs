use crate::plugins::games::uo::opcodes::Opcode;
use crate::plugins::games::uo::protocol::{self, items};

use super::processors::Decode;

pub(super) fn handler(opcode: u8) -> Option<Decode> {
    Some(Decode(match opcode {
        Opcode::PACKET_LIST => |packet, config| {
            protocol::read(packet, |f, _| items::packet_list(f, config.game.version))
        },
        Opcode::ASSIST_VERSION
        | Opcode::CONFIGURATION_FILE
        | Opcode::EXTENDED_COMMAND
        | Opcode::ENCODED_COMMAND
        | Opcode::KRRIOS
        | Opcode::ORION_MESSAGE
        | Opcode::RAZOR_HANDSHAKE
        | Opcode::UNKNOWN_32 => protocol::inspect,
        _ => return None,
    }))
}

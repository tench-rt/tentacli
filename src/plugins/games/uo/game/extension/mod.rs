mod assist_version;
mod configuration_file;
mod encoded_command;
mod extended_command;
mod krrios;
mod orion_message;
mod packet_list;
mod razor_handshake;
mod unknown_32;

use super::processors::Inspect;
use crate::client::prelude::*;
use crate::plugins::games::uo::opcodes::Opcode;

pub(super) struct ExtensionProcessor;

impl Processor for ExtensionProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match handler(u8::try_from(opcode)?) {
            Some(handler) => vec![handler],
            None => vec![],
        })
    }
}

pub(super) fn handler(opcode: u8) -> Option<Box<dyn Inspect>> {
    Some(match opcode {
        Opcode::PACKET_LIST => Box::new(packet_list::Handler),
        Opcode::ASSIST_VERSION => Box::new(assist_version::Handler),
        Opcode::CONFIGURATION_FILE => Box::new(configuration_file::Handler),
        Opcode::EXTENDED_COMMAND => Box::new(extended_command::Handler),
        Opcode::ENCODED_COMMAND => Box::new(encoded_command::Handler),
        Opcode::KRRIOS => Box::new(krrios::Handler),
        Opcode::ORION_MESSAGE => Box::new(orion_message::Handler),
        Opcode::RAZOR_HANDSHAKE => Box::new(razor_handshake::Handler),
        Opcode::UNKNOWN_32 => Box::new(unknown_32::Handler),
        _ => return None,
    })
}

mod disconnect;
mod extra_info;
mod hltv;
mod move_vars;
mod resource_request;
mod server_command;
mod server_info;
mod signon;
mod version;

use crate::client::prelude::*;
use crate::plugins::games::cs16::goldsrc::opcodes::Service as Opcode;

pub struct SignonProcessor;

impl Processor for SignonProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let PacketOpcode::U8(code) = opcode else {
            return Ok(vec![]);
        };
        Ok(match *code {
            Opcode::SVC_SERVERINFO => vec![Box::new(server_info::Handler)],
            Opcode::SVC_SIGNONNUM => vec![Box::new(signon::Handler)],
            Opcode::SVC_STUFFTEXT => vec![Box::new(server_command::Handler)],
            Opcode::SVC_DISCONNECT => vec![Box::new(disconnect::Handler)],
            Opcode::SVC_VERSION => vec![Box::new(version::Handler)],
            Opcode::SVC_SENDEXTRAINFO => vec![Box::new(extra_info::Handler)],
            Opcode::SVC_NEWMOVEVARS => vec![Box::new(move_vars::Handler)],
            Opcode::SVC_RESOURCEREQUEST => vec![Box::new(resource_request::Handler)],
            Opcode::SVC_HLTV => vec![Box::new(hltv::Handler)],
            _ => vec![],
        })
    }
}

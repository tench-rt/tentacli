mod player_info;
mod register;

use crate::client::prelude::*;
use crate::plugins::games::cs16::goldsrc::opcodes::Service as Opcode;

pub struct UserInfoProcessor;

impl Processor for UserInfoProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let PacketOpcode::U8(code) = opcode else {
            return Ok(vec![]);
        };
        Ok(match *code {
            Opcode::SVC_NEWUSERMSG => vec![Box::new(register::Handler)],
            Opcode::SVC_UPDATEUSERINFO => vec![Box::new(player_info::Handler)],
            _ => vec![],
        })
    }
}

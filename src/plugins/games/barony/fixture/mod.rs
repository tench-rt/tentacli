mod activate_shrine;
mod close_assist_shrine;
mod close_cauldron;
mod close_mailbox;
mod close_workbench;
mod leaves;
mod lock_key;
mod open_assist_shrine;
mod open_cauldron;
mod open_mailbox;
mod open_workbench;
mod sign;
mod types;

use crate::client::prelude::*;
use crate::plugins::games::barony::frame;
use crate::plugins::games::barony::opcodes::Opcode;

pub(super) struct FixtureProcessor;

impl Processor for FixtureProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let Some(tag) = frame::tag(opcode) else {
            return Ok(vec![]);
        };
        Ok(match tag {
            Opcode::ASSO => vec![Box::new(open_assist_shrine::Handler)],
            Opcode::CAUO => vec![Box::new(open_cauldron::Handler)],
            Opcode::WRKO => vec![Box::new(open_workbench::Handler)],
            Opcode::MBXO => vec![Box::new(open_mailbox::Handler)],
            Opcode::DAED => vec![Box::new(activate_shrine::Handler)],
            Opcode::ASCL => vec![Box::new(close_assist_shrine::Handler)],
            Opcode::CAUC => vec![Box::new(close_cauldron::Handler)],
            Opcode::WRKC => vec![Box::new(close_workbench::Handler)],
            Opcode::MBXC => vec![Box::new(close_mailbox::Handler)],
            Opcode::LKEY => vec![Box::new(lock_key::Handler)],
            Opcode::LEAF => vec![Box::new(leaves::Handler)],
            Opcode::SIGN => vec![Box::new(sign::Handler)],
            _ => vec![],
        })
    }
}

mod close;
mod hostility;
mod open;
mod stock;

use crate::client::prelude::*;
use crate::plugins::games::barony::frame;
use crate::plugins::games::barony::opcodes::Opcode;

pub(super) struct ShopProcessor;

impl Processor for ShopProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let Some(tag) = frame::tag(opcode) else {
            return Ok(vec![]);
        };
        Ok(match tag {
            Opcode::SHOP => vec![Box::new(open::Handler)],
            Opcode::SHPC => vec![Box::new(close::Handler)],
            Opcode::SHPI => vec![Box::new(stock::Handler)],
            Opcode::SHPH => vec![Box::new(hostility::Handler)],
            _ => vec![],
        })
    }
}

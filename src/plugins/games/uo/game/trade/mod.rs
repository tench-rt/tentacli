mod buy_list;
mod secure_trade;
mod sell_list;
mod vendor_buy;

use super::processors::Inspect;
use crate::client::prelude::*;
use crate::plugins::games::uo::opcodes::Opcode;

pub(super) struct TradeProcessor;

impl Processor for TradeProcessor {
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
        Opcode::VENDOR_BUY => Box::new(vendor_buy::Handler),
        Opcode::BUY_LIST => Box::new(buy_list::Handler),
        Opcode::SELL_LIST => Box::new(sell_list::Handler),
        Opcode::TRADE => Box::new(secure_trade::Handler),
        _ => return None,
    })
}

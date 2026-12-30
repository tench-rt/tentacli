mod data;
mod notification_full;
mod notification_update;
mod remove_settlement_data;

use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct SettlementProcessor;

impl Processor for SettlementProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match u16::try_from(opcode)? {
            Opcode::SETTLEMENT_DATA => vec![Box::new(data::Handler)],
            Opcode::REMOVE_SETTLEMENT_DATA => vec![Box::new(remove_settlement_data::Handler)],
            Opcode::SETTLEMENT_NOTIFICATION_FULL => vec![Box::new(notification_full::Handler)],
            Opcode::SETTLEMENT_NOTIFICATION_UPDATE => vec![Box::new(notification_update::Handler)],
            _ => vec![],
        })
    }
}

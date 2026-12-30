mod adventure_party_add;
mod adventure_party_buff_policy;
mod adventure_party_remove;
mod adventure_party_sync;
mod adventure_party_update;
pub(super) mod types;

use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct PartyProcessor;

impl Processor for PartyProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match u16::try_from(opcode)? {
            Opcode::ADVENTURE_PARTY_SYNC => vec![Box::new(adventure_party_sync::Handler)],
            Opcode::ADVENTURE_PARTY_ADD => vec![Box::new(adventure_party_add::Handler)],
            Opcode::ADVENTURE_PARTY_REMOVE => vec![Box::new(adventure_party_remove::Handler)],
            Opcode::ADVENTURE_PARTY_BUFF_POLICY => {
                vec![Box::new(adventure_party_buff_policy::Handler)]
            }
            Opcode::ADVENTURE_PARTY_UPDATE => vec![Box::new(adventure_party_update::Handler)],
            _ => vec![],
        })
    }
}

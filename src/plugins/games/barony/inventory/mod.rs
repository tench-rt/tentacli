mod armor;
mod attracted;
mod bell_loot;
mod breakable_loot;
mod drop_item;
mod equip;
mod gold;
mod ground_item;
mod pushed;
mod receive;
mod receive_equipped;
mod types;
mod use_item;

use crate::client::prelude::*;
use crate::plugins::games::barony::frame;
use crate::plugins::games::barony::opcodes::Opcode;

pub(super) struct InventoryProcessor;

impl Processor for InventoryProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let Some(tag) = frame::tag(opcode) else {
            return Ok(vec![]);
        };
        Ok(match tag {
            Opcode::BREK => vec![Box::new(breakable_loot::Handler)],
            Opcode::BELI => vec![Box::new(bell_loot::Handler)],
            Opcode::ATTI => vec![Box::new(attracted::Handler)],
            Opcode::GHOI => vec![Box::new(pushed::Handler)],
            Opcode::ITEM => vec![Box::new(receive::Handler)],
            Opcode::ITEQ => vec![Box::new(receive_equipped::Handler)],
            Opcode::ITMU => vec![Box::new(ground_item::Handler)],
            Opcode::ARMR => vec![Box::new(armor::Handler)],
            Opcode::GOLD => vec![Box::new(gold::Handler)],
            _ => vec![],
        })
    }

    fn inspect_outgoing(&self, packet: &mut Packet, _: &CtxMap) -> anyhow::Result<()> {
        let Some(tag) = frame::tag(&packet.metadata.opcode) else {
            return Ok(());
        };
        match tag {
            Opcode::ITMU => ground_item::inspect(packet),
            Opcode::USEI => use_item::inspect(packet),
            Opcode::DROP => drop_item::inspect(packet),
            Opcode::EQUI | Opcode::EQUS => equip::inspect(packet),
            _ => Ok(()),
        }
    }
}

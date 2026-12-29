mod cannon;
mod gem_lock;
mod mass_wire;
mod payment;
mod switch;

use crate::client::prelude::*;
use crate::plugins::games::terraria::opcodes::Opcode;

pub(super) struct WiringProcessor;

impl Processor for WiringProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::HIT_SWITCH) => vec![Box::new(switch::Handler)],
            PacketOpcode::U8(Opcode::GEM_LOCK_TOGGLE) => vec![Box::new(gem_lock::Handler)],
            PacketOpcode::U8(Opcode::WIRED_CANNON_SHOT) => vec![Box::new(cannon::Handler)],
            PacketOpcode::U8(Opcode::MASS_WIRE_OPERATION) => vec![Box::new(mass_wire::Handler)],
            PacketOpcode::U8(Opcode::MASS_WIRE_OPERATION_PAY) => vec![Box::new(payment::Handler)],
            _ => vec![],
        })
    }
}

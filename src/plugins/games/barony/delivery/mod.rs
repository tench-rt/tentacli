//! Barony net.cpp acknowledges a reliable frame before handling the inner
//! packet. Even an unknown tag or a retransmission must receive GOTP.

mod confirm;
mod receipt;

pub(super) use receipt::wrap;

use crate::client::prelude::*;
use crate::plugins::games::barony::frame;
use crate::plugins::games::barony::opcodes::Opcode;

pub(super) struct DeliveryProcessor;

impl Processor for DeliveryProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let mut handlers: Vec<Box<dyn PacketHandler>> = Vec::new();
        if frame::reliable(opcode) {
            handlers.push(Box::new(receipt::Handler));
        }
        if frame::tag(opcode) == Some(Opcode::GOTP) {
            handlers.push(Box::new(confirm::Handler));
        }
        Ok(handlers)
    }

    fn inspect_outgoing(&self, packet: &mut Packet, _: &CtxMap) -> anyhow::Result<()> {
        if frame::reliable(&packet.metadata.opcode) {
            receipt::inspect(packet)?;
        }
        if frame::tag(&packet.metadata.opcode) == Some(Opcode::GOTP) {
            confirm::inspect(packet)?;
        }
        Ok(())
    }
}

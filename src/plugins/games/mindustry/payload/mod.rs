mod destroy_payload;
mod footprint;
mod payload_dropped;
mod picked_build_payload;
mod picked_unit_payload;
mod request_build_payload;
mod request_drop_payload;
mod request_unit_payload;
mod tracking;
mod unit_entered_payload;

pub(super) use tracking::{Drops, clear_footprint, pickup, reconcile};

use crate::client::prelude::*;
use crate::plugins::games::mindustry::opcodes::Opcode;

pub(super) struct PayloadProcessor;

impl Processor for PayloadProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::DESTROY_PAYLOAD) => vec![Box::new(destroy_payload::Handler)],
            PacketOpcode::U8(Opcode::PAYLOAD_DROPPED) => vec![Box::new(payload_dropped::Handler)],
            PacketOpcode::U8(Opcode::PICKED_BUILD_PAYLOAD) => {
                vec![Box::new(picked_build_payload::Handler)]
            }
            PacketOpcode::U8(Opcode::PICKED_UNIT_PAYLOAD) => {
                vec![Box::new(picked_unit_payload::Handler)]
            }
            PacketOpcode::U8(Opcode::UNIT_ENTERED_PAYLOAD) => {
                vec![Box::new(unit_entered_payload::Handler)]
            }
            PacketOpcode::U8(Opcode::REQUEST_BUILD_PAYLOAD) => {
                vec![Box::new(request_build_payload::Handler)]
            }
            PacketOpcode::U8(Opcode::REQUEST_UNIT_PAYLOAD) => {
                vec![Box::new(request_unit_payload::Handler)]
            }
            PacketOpcode::U8(Opcode::REQUEST_DROP_PAYLOAD) => {
                vec![Box::new(request_drop_payload::Handler)]
            }
            _ => vec![],
        })
    }
}

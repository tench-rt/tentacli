mod consistency;
mod customization;
mod decal;
mod light_style;
mod list;
mod location;
mod studio;
mod transfer_failed;

pub use consistency::{Check, Consistency, prepare};

use crate::client::prelude::*;
use crate::plugins::games::cs16::goldsrc::opcodes::Service as Opcode;

pub struct ResourceProcessor;

impl Processor for ResourceProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let PacketOpcode::U8(code) = opcode else {
            return Ok(vec![]);
        };
        Ok(match *code {
            Opcode::SVC_RESOURCELIST => vec![Box::new(list::Handler)],
            Opcode::SVC_CUSTOMIZATION => vec![Box::new(customization::Handler)],
            Opcode::SVC_RESOURCELOCATION => vec![Box::new(location::Handler)],
            Opcode::SVC_FILETXFERFAILED => vec![Box::new(transfer_failed::Handler)],
            Opcode::SVC_DECALNAME => vec![Box::new(decal::Handler)],
            Opcode::SVC_LIGHTSTYLE => vec![Box::new(light_style::Handler)],
            _ => vec![],
        })
    }
}

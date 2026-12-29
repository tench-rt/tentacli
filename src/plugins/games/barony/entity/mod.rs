mod appearance;
mod body_part;
mod body_parts;
mod check_entity;
mod delete;
mod flag;
mod float_skill;
mod ghost_float;
mod selection;
mod skill;
mod stat_flag;
mod types;
mod update;

pub(super) use types::Reference;

use crate::client::prelude::*;
use crate::plugins::games::barony::frame;
use crate::plugins::games::barony::opcodes::Opcode;

pub(super) struct EntityProcessor;

impl Processor for EntityProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let Some(tag) = frame::tag(opcode) else {
            return Ok(vec![]);
        };
        Ok(match tag {
            Opcode::GHFS => vec![Box::new(ghost_float::Handler)],
            Opcode::ENTU => vec![Box::new(update::Handler)],
            Opcode::ENTA => vec![Box::new(appearance::Handler)],
            Opcode::ENSF => vec![Box::new(stat_flag::Handler)],
            Opcode::ENTD => vec![Box::new(delete::Handler)],
            Opcode::ENTS => vec![Box::new(skill::Handler)],
            Opcode::ENFS => vec![Box::new(float_skill::Handler)],
            Opcode::ENTF => vec![Box::new(flag::Handler)],
            Opcode::ENTB => vec![Box::new(body_part::Handler)],
            Opcode::BDYI => vec![Box::new(body_parts::Handler)],
            _ => vec![],
        })
    }

    fn inspect_outgoing(&self, packet: &mut Packet, _: &CtxMap) -> anyhow::Result<()> {
        let Some(tag) = frame::tag(&packet.metadata.opcode) else {
            return Ok(());
        };
        match tag {
            Opcode::CKIR | Opcode::CKOR => selection::inspect(packet),
            Opcode::ENTE => check_entity::inspect(packet),
            _ => Ok(()),
        }
    }
}

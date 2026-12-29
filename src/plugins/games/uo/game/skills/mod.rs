mod skill_list;
mod update_skill_data;

use super::processors::Inspect;
use crate::client::prelude::*;
use crate::plugins::games::uo::opcodes::Opcode;

pub(super) struct SkillProcessor;

impl Processor for SkillProcessor {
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
        Opcode::SKILLS => Box::new(skill_list::Handler),
        Opcode::UPDATE_SKILL_DATA => Box::new(update_skill_data::Handler),
        _ => return None,
    })
}

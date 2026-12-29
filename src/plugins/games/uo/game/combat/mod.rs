mod attack_accepted;
mod attack_ended;
mod attack_target;
mod blood;
mod buff;
mod damage;
mod death_animation;
mod death_status;
mod swing;
mod war_mode;

use super::processors::Inspect;
use crate::client::prelude::*;
use crate::plugins::games::uo::opcodes::Opcode;

pub(super) struct CombatProcessor;

impl Processor for CombatProcessor {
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
        Opcode::ATTACK_TARGET => Box::new(attack_target::Handler),
        Opcode::WAR_MODE => Box::new(war_mode::Handler),
        Opcode::DAMAGE => Box::new(damage::Handler),
        Opcode::BLOOD => Box::new(blood::Handler),
        Opcode::ATTACK_ACCEPTED => Box::new(attack_accepted::Handler),
        Opcode::SWING => Box::new(swing::Handler),
        Opcode::ATTACK_ENDED => Box::new(attack_ended::Handler),
        Opcode::DEATH_ANIMATION => Box::new(death_animation::Handler),
        Opcode::BUFF => Box::new(buff::Handler),
        Opcode::DEATH_STATUS => Box::new(death_status::Handler),
        _ => return None,
    })
}

mod account;
mod bot_voice;
mod health;
mod location;
mod radar;
mod spectator_health;
mod target_health;

use crate::client::prelude::*;
use crate::plugins::games::cs16::opcodes::UserMessage as Opcode;

pub struct PlayerProcessor;

impl Processor for PlayerProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let PacketOpcode::Text(code) = opcode else {
            return Ok(vec![]);
        };
        Ok(match code.as_str() {
            Opcode::HEALTH_INFO => vec![Box::new(health::Handler)],
            Opcode::ACCOUNT => vec![Box::new(account::Handler)],
            Opcode::LOCATION => vec![Box::new(location::Handler)],
            Opcode::RADAR => vec![Box::new(radar::Handler)],
            Opcode::BOT_VOICE => vec![Box::new(bot_voice::Handler)],
            Opcode::SPEC_HEALTH2 => vec![Box::new(spectator_health::Handler)],
            Opcode::SPEC_HEALTH => vec![Box::new(target_health::Handler)],
            _ => vec![],
        })
    }
}

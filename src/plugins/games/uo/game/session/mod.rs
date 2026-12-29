mod check_version;
mod game_central_monitor;
mod god_mode;
mod kick_player;
mod kr_encryption_response;
mod login_delay;
mod pause;
mod restart_version;
mod sequence;
mod version_ok;

use super::processors::Inspect;
use crate::client::prelude::*;
use crate::plugins::games::uo::opcodes::Opcode;

pub(super) struct SessionProcessor;

impl Processor for SessionProcessor {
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
        Opcode::KICK_PLAYER => Box::new(kick_player::Handler),
        Opcode::GOD_MODE => Box::new(god_mode::Handler),
        Opcode::PAUSE => Box::new(pause::Handler),
        Opcode::KR_ENCRYPTION_RESPONSE => Box::new(kr_encryption_response::Handler),
        Opcode::LOGIN_DELAY => Box::new(login_delay::Handler),
        Opcode::VERSION_OK => Box::new(version_ok::Handler),
        Opcode::CHECK_VERSION => Box::new(check_version::Handler),
        Opcode::RESTART_VERSION => Box::new(restart_version::Handler),
        Opcode::SEQUENCE => Box::new(sequence::Handler),
        Opcode::GAME_CENTRAL_MONITOR => Box::new(game_central_monitor::Handler),
        _ => return None,
    })
}

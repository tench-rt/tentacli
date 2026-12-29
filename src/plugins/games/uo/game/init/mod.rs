mod client_version;
mod create_character;
mod game_login;
mod login_complete;
mod logout_ack;
mod select_character;
mod supported_features;

pub(super) use game_login::Builder;

use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::login;
use crate::plugins::games::uo::opcodes::Opcode;
use select_character::Mode;

// A login server may send game metadata before the relay. Parsing the list
// here must neither select a character nor consume InitProcessor's first list.
pub(super) struct PreviewProcessor;

impl Processor for PreviewProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match u8::try_from(opcode)? {
            Opcode::CHARACTER_LIST => vec![Box::new(select_character::Handler(Mode::Preview))],
            Opcode::SUPPORTED_FEATURES => {
                vec![Box::new(supported_features::Handler { preview: true })]
            }
            Opcode::CLIENT_VERSION => vec![Box::new(client_version::Handler { preview: true })],
            Opcode::LOGOUT_ACK => vec![Box::new(logout_ack::Handler { preview: true })],
            _ => vec![],
        })
    }
}

#[derive(Default)]
pub(super) struct InitProcessor {
    character_list_received: bool,
}

impl Processor for InitProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let opcode = u8::try_from(opcode)?;
        Ok(match opcode {
            // A repeated list must never send another create or play request.
            Opcode::CHARACTER_LIST => {
                let mode = if self.character_list_received {
                    Mode::Repeat
                } else {
                    Mode::Select
                };
                self.character_list_received = true;
                vec![Box::new(select_character::Handler(mode))]
            }
            Opcode::SUPPORTED_FEATURES => {
                vec![Box::new(supported_features::Handler { preview: false })]
            }
            Opcode::CLIENT_VERSION => vec![Box::new(client_version::Handler { preview: false })],
            Opcode::LOGIN_COMPLETE => vec![Box::new(login_complete::Handler)],
            Opcode::LOGOUT_ACK => vec![Box::new(logout_ack::Handler { preview: false })],
            _ => login::handlers(opcode, true),
        })
    }
}

pub(super) fn inspect(packet: &mut Packet, config: &Config) -> anyhow::Result<bool> {
    match u8::try_from(&packet.metadata.opcode)? {
        Opcode::CHARACTER_LIST => {
            select_character::read_list(packet, config.game.version)?;
        }
        Opcode::SUPPORTED_FEATURES => supported_features::inspect(packet)?,
        Opcode::CLIENT_VERSION => client_version::inspect(packet)?,
        Opcode::LOGOUT_ACK => logout_ack::inspect(packet)?,
        _ => return Ok(false),
    }
    Ok(true)
}

use std::sync::{Arc, Mutex};

mod account_data_times;
mod addon_info;
mod auth_challenge;
pub(super) mod auth_response;
mod init_world_states;
mod join_channels;
mod motd;
mod player_login;
pub(super) use player_login::IsLogged;
mod request_characters;
mod select_character;
mod set_time_speed;
mod set_weather;
mod verify_world;

use crate::client::prelude::*;
use crate::plugins::games::wow::wotlk::opcodes::Opcode;

#[derive(Default)]
pub struct InitProcessor {
    guid: Arc<Mutex<u64>>,
    is_logged_in: Arc<Mutex<bool>>,
}

#[async_trait::async_trait]
impl Processor for InitProcessor {
    async fn process(
        &mut self,
        packet: &mut Packet,
        context: Arc<tokio::sync::RwLock<CtxMap>>,
    ) -> anyhow::Result<Option<Vec<HandlerOutput>>> {
        let mut handlers: Vec<Box<dyn PacketHandler>> = match packet.metadata.opcode {
            PacketOpcode::U16(Opcode::SMSG_AUTH_RESPONSE) if !auth_response::accepted(packet) => {
                vec![Box::new(auth_response::Handler)]
            }
            PacketOpcode::U16(
                Opcode::SMSG_KICK_REASON
                | Opcode::SMSG_LOGOUT_COMPLETE
                | Opcode::SMSG_CHARACTER_LOGIN_FAILED,
            ) => {
                return Ok(Some(vec![HandlerOutput::Requests(vec![Request::Drop(
                    super::PLUGIN_LABEL,
                )])]));
            }
            _ => {
                let guard = context.read().await;
                self.get_handlers(&packet.metadata.opcode, &guard)?
            }
        };
        self.call_handlers(&mut handlers, packet, context).await
    }

    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let opcode: u16 = opcode.try_into()?;

        Ok(match opcode {
            Opcode::SMSG_AUTH_CHALLENGE => vec![Box::new(auth_challenge::Handler)],
            Opcode::SMSG_AUTH_RESPONSE => vec![
                Box::new(auth_response::Handler),
                Box::new(account_data_times::Handler),
                Box::new(request_characters::Handler {
                    guid: self.guid.clone(),
                    is_logged_in: self.is_logged_in.clone(),
                }),
            ],
            Opcode::SMSG_LOGIN_VERIFY_WORLD => vec![
                Box::new(verify_world::Handler),
                Box::new(join_channels::Handler),
            ],
            Opcode::SMSG_MOTD => vec![Box::new(motd::Handler)],
            Opcode::SMSG_LOGIN_SETTIMESPEED => vec![Box::new(set_time_speed::Handler)],
            Opcode::SMSG_WEATHER => vec![Box::new(set_weather::Handler)],
            Opcode::SMSG_INIT_WORLD_STATES => vec![Box::new(init_world_states::Handler)],
            Opcode::SMSG_CHAR_ENUM => vec![
                Box::new(select_character::Handler {
                    guid: self.guid.clone(),
                }),
                Box::new(player_login::Handler {
                    guid: self.guid.clone(),
                    is_logged_in: self.is_logged_in.clone(),
                }),
            ],
            Opcode::SMSG_ADDON_INFO => vec![Box::new(addon_info::Handler)],
            _ => vec![],
        })
    }
}

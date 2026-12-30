mod character_select_error;
mod client_installed_dlc;
mod connect_approved;
mod disconnect;
mod mods_mismatch;
mod need_request_self;
mod network_update;
mod performance_result;
mod performance_start;
mod permission_update;
mod ping;
mod player_latency;
mod request_client_installed_dlc;
mod request_client_stats;
mod request_password;
mod request_session;
mod server_status;
pub(super) mod types;

use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct SessionProcessor;

impl Processor for SessionProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match u16::try_from(opcode)? {
            Opcode::SERVER_STATUS => vec![Box::new(server_status::Handler)],
            Opcode::PING => vec![Box::new(ping::Handler)],
            Opcode::DISCONNECT => vec![Box::new(disconnect::Handler)],
            Opcode::CONNECT_APPROVED => vec![Box::new(connect_approved::Handler)],
            Opcode::REQUEST_SESSION => vec![Box::new(request_session::Handler)],
            Opcode::MODS_MISMATCH => vec![Box::new(mods_mismatch::Handler)],
            Opcode::REQUEST_PASSWORD => vec![Box::new(request_password::Handler)],
            Opcode::CHARACTER_SELECT_ERROR => vec![Box::new(character_select_error::Handler)],
            Opcode::REQUEST_CLIENT_STATS => vec![Box::new(request_client_stats::Handler)],
            Opcode::PERMISSION_UPDATE => vec![Box::new(permission_update::Handler)],
            Opcode::REQUEST_CLIENT_INSTALLED_DLC => {
                vec![Box::new(request_client_installed_dlc::Handler)]
            }
            Opcode::NEED_REQUEST_SELF => vec![Box::new(need_request_self::Handler)],
            Opcode::PLAYER_LATENCY => vec![Box::new(player_latency::Handler)],
            Opcode::CLIENT_INSTALLED_DLC => vec![Box::new(client_installed_dlc::Handler)],
            Opcode::NETWORK_UPDATE => vec![Box::new(network_update::Handler)],
            Opcode::PERFORMANCE_START => vec![Box::new(performance_start::Handler)],
            Opcode::PERFORMANCE_RESULT => vec![Box::new(performance_result::Handler)],
            _ => vec![],
        })
    }
}

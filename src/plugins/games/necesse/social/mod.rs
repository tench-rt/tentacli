mod chat_message;
pub(super) mod client_relationship_data;
mod cmd_autocomplete;
mod mob_chat;
mod open_help_form;
mod player_joined_team;
mod player_kissed_packet;
mod player_left_team;
mod player_team_invite_receive;
mod player_team_request_receive;
mod start_expression;
mod status_message;
pub(super) mod types;
mod unique_float_text;

use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct SocialProcessor;

impl Processor for SocialProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match u16::try_from(opcode)? {
            Opcode::CHAT_MESSAGE => vec![Box::new(chat_message::Handler)],
            Opcode::CMD_AUTOCOMPLETE => vec![Box::new(cmd_autocomplete::Handler)],
            Opcode::OPEN_HELP_FORM => vec![Box::new(open_help_form::Handler)],
            Opcode::STATUS_MESSAGE => vec![Box::new(status_message::Handler)],
            Opcode::PLAYER_JOINED_TEAM => vec![Box::new(player_joined_team::Handler)],
            Opcode::PLAYER_LEFT_TEAM => vec![Box::new(player_left_team::Handler)],
            Opcode::PLAYER_TEAM_INVITE_RECEIVE => {
                vec![Box::new(player_team_invite_receive::Handler)]
            }
            Opcode::PLAYER_TEAM_REQUEST_RECEIVE => {
                vec![Box::new(player_team_request_receive::Handler)]
            }
            Opcode::UNIQUE_FLOAT_TEXT => vec![Box::new(unique_float_text::Handler)],
            Opcode::START_EXPRESSION => vec![Box::new(start_expression::Handler)],
            Opcode::CLIENT_RELATIONSHIP_DATA => vec![Box::new(client_relationship_data::Handler)],
            Opcode::PLAYER_KISSED_PACKET => vec![Box::new(player_kissed_packet::Handler)],
            Opcode::MOB_CHAT => vec![Box::new(mob_chat::Handler)],
            _ => vec![],
        })
    }
}

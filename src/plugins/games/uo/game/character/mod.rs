mod account_id;
mod change_character;
mod change_password;
mod character_list_update;
mod character_profile;
mod character_transfer;
mod delete_character_error;
mod login_confirm;
mod notify_friend;
mod paperdoll;
mod paperdoll_old;
mod use_key;

use super::processors::Inspect;
use crate::client::prelude::*;
use crate::plugins::games::uo::opcodes::Opcode;

pub(super) struct CharacterProcessor;

impl Processor for CharacterProcessor {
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
        Opcode::LOGIN_CONFIRM => Box::new(login_confirm::Handler),
        Opcode::DELETE_CHARACTER_ERROR => Box::new(delete_character_error::Handler),
        Opcode::CHANGE_CHARACTER => Box::new(change_character::Handler),
        Opcode::CHARACTER_LIST_UPDATE => Box::new(character_list_update::Handler),
        Opcode::PAPERDOLL => Box::new(paperdoll::Handler),
        Opcode::CHARACTER_TRANSFER => Box::new(character_transfer::Handler),
        Opcode::CHARACTER_PROFILE => Box::new(character_profile::Handler),
        Opcode::ACCOUNT_ID => Box::new(account_id::Handler),
        Opcode::PAPERDOLL_OLD => Box::new(paperdoll_old::Handler),
        Opcode::CHANGE_PASSWORD => Box::new(change_password::Handler),
        Opcode::NOTIFY_FRIEND => Box::new(notify_friend::Handler),
        Opcode::USE_KEY => Box::new(use_key::Handler),
        _ => return None,
    })
}

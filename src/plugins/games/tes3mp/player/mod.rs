mod ally;
mod anim_flags;
mod anim_play;
mod attack;
mod attribute;
mod base_info;
mod book;
mod bounty;
mod cast;
mod cell_change;
mod cell_state;
mod character_generation;
mod chat;
mod class;
mod cooldowns;
mod death;
mod disconnect;
mod equipment;
mod faction;
mod gui;
mod header_only;
mod inventory;
mod item_use;
mod jail;
mod journal;
mod level;
mod miscellaneous;
mod momentum;
mod position;
mod quick_keys;
mod reputation;
mod resurrect;
mod settings;
mod shapeshift;
mod skill;
mod speech;
mod spellbook;
mod spells;
mod stats;
mod topic;
mod types;

use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct PlayerProcessor;

impl Processor for PlayerProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match u8::try_from(opcode)? {
            Opcode::ID_PLAYER_ALLY => vec![Box::new(ally::Handler)],
            Opcode::ID_PLAYER_ANIM_FLAGS => vec![Box::new(anim_flags::Handler)],
            Opcode::ID_PLAYER_ANIM_PLAY => vec![Box::new(anim_play::Handler)],
            Opcode::ID_PLAYER_ATTACK => vec![Box::new(attack::Handler)],
            Opcode::ID_PLAYER_ATTRIBUTE => vec![Box::new(attribute::Handler)],
            Opcode::ID_PLAYER_BASEINFO => vec![Box::new(base_info::Handler)],
            Opcode::ID_PLAYER_BEHAVIOR | Opcode::ID_PLAYER_INPUT | Opcode::ID_PLAYER_REST => {
                vec![Box::new(header_only::Handler)]
            }
            Opcode::ID_PLAYER_BOOK => vec![Box::new(book::Handler)],
            Opcode::ID_PLAYER_BOUNTY => vec![Box::new(bounty::Handler)],
            Opcode::ID_PLAYER_CAST => vec![Box::new(cast::Handler)],
            Opcode::ID_PLAYER_CELL_CHANGE => vec![Box::new(cell_change::Handler)],
            Opcode::ID_PLAYER_CELL_STATE => vec![Box::new(cell_state::Handler)],
            Opcode::ID_PLAYER_CHARGEN => vec![Box::new(character_generation::Handler)],
            Opcode::ID_CHAT_MESSAGE => vec![Box::new(chat::Handler)],
            Opcode::ID_PLAYER_CHARCLASS => vec![Box::new(class::Handler)],
            Opcode::ID_PLAYER_COOLDOWNS => vec![Box::new(cooldowns::Handler)],
            Opcode::ID_PLAYER_DEATH => vec![Box::new(death::Handler)],
            Opcode::ID_USER_DISCONNECTED => vec![Box::new(disconnect::Handler)],
            Opcode::ID_PLAYER_EQUIPMENT => vec![Box::new(equipment::Handler)],
            Opcode::ID_PLAYER_FACTION => vec![Box::new(faction::Handler)],
            Opcode::ID_GUI_MESSAGEBOX => vec![Box::new(gui::Handler)],
            Opcode::ID_PLAYER_INVENTORY => vec![Box::new(inventory::Handler)],
            Opcode::ID_PLAYER_ITEM_USE => vec![Box::new(item_use::Handler)],
            Opcode::ID_PLAYER_JAIL => vec![Box::new(jail::Handler)],
            Opcode::ID_PLAYER_JOURNAL => vec![Box::new(journal::Handler)],
            Opcode::ID_PLAYER_LEVEL => vec![Box::new(level::Handler)],
            Opcode::ID_PLAYER_MISCELLANEOUS => vec![Box::new(miscellaneous::Handler)],
            Opcode::ID_PLAYER_MOMENTUM => vec![Box::new(momentum::Handler)],
            Opcode::ID_PLAYER_POSITION => vec![Box::new(position::Handler)],
            Opcode::ID_PLAYER_QUICKKEYS => vec![Box::new(quick_keys::Handler)],
            Opcode::ID_PLAYER_REPUTATION => vec![Box::new(reputation::Handler)],
            Opcode::ID_PLAYER_RESURRECT => vec![Box::new(resurrect::Handler)],
            Opcode::ID_GAME_SETTINGS => vec![Box::new(settings::Handler)],
            Opcode::ID_PLAYER_SHAPESHIFT => vec![Box::new(shapeshift::Handler)],
            Opcode::ID_PLAYER_SKILL => vec![Box::new(skill::Handler)],
            Opcode::ID_PLAYER_SPEECH => vec![Box::new(speech::Handler)],
            Opcode::ID_PLAYER_SPELLBOOK => vec![Box::new(spellbook::Handler)],
            Opcode::ID_PLAYER_SPELLS_ACTIVE => vec![Box::new(spells::Handler)],
            Opcode::ID_PLAYER_STATS_DYNAMIC => vec![Box::new(stats::Handler)],
            Opcode::ID_PLAYER_TOPIC => vec![Box::new(topic::Handler)],
            _ => vec![],
        })
    }
}

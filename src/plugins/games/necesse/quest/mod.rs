mod assigned;
mod giver_update;
mod journal_challenge_completed;
mod journal_updated;
mod player_dirty_story;
mod quests;
mod remove;
mod share_receive;
pub(super) mod types;
mod update;

use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct QuestProcessor;

impl Processor for QuestProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match u16::try_from(opcode)? {
            Opcode::QUESTS => vec![Box::new(quests::Handler)],
            Opcode::QUEST => vec![Box::new(assigned::Handler)],
            Opcode::QUEST_UPDATE => vec![Box::new(update::Handler)],
            Opcode::QUEST_REMOVE => vec![Box::new(remove::Handler)],
            Opcode::QUEST_SHARE_RECEIVE => vec![Box::new(share_receive::Handler)],
            Opcode::PLAYER_DIRTY_STORY => vec![Box::new(player_dirty_story::Handler)],
            Opcode::QUEST_GIVER_UPDATE => vec![Box::new(giver_update::Handler)],
            Opcode::JOURNAL_UPDATED => vec![Box::new(journal_updated::Handler)],
            Opcode::JOURNAL_CHALLENGE_COMPLETED => {
                vec![Box::new(journal_challenge_completed::Handler)]
            }
            _ => vec![],
        })
    }
}

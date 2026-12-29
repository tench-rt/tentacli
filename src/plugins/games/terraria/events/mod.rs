mod achievement;
mod achievement_npc;
mod alignment;
mod angler;
mod angler_finished;
mod banners;
mod bestiary;
mod cavern_types;
mod crystal;
mod event_values;
mod golf;
mod invasion;
mod misc;
mod moon_lord;
mod next_wave;
mod party;
mod quest_effect;
mod shields;
mod skip_wait;
mod summon;
mod time;
mod wipe;

use crate::client::prelude::*;
use crate::plugins::games::terraria::opcodes::{Module, Opcode};

pub(super) struct EventProcessor;

impl Processor for EventProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::SET_TIME) => vec![Box::new(time::Handler)],
            PacketOpcode::U8(Opcode::MISC_DATA_SYNC) => vec![Box::new(misc::Handler)],
            PacketOpcode::U8(Opcode::WORLD_ALIGNMENT) => vec![Box::new(alignment::Handler)],
            PacketOpcode::U8(Opcode::SPAWN_BOSS_USE_LICENSE_START_EVENT) => {
                vec![Box::new(summon::Handler)]
            }
            PacketOpcode::U8(Opcode::ANGLER_QUEST) => vec![Box::new(angler::Handler)],
            PacketOpcode::U8(Opcode::ANGLER_QUEST_FINISHED) => {
                vec![Box::new(angler_finished::Handler)]
            }
            PacketOpcode::U8(Opcode::INVASION_PROGRESS_REPORT) => vec![Box::new(invasion::Handler)],
            PacketOpcode::U8(Opcode::ACHIEVEMENT_NPC_KILLED) => {
                vec![Box::new(achievement_npc::Handler)]
            }
            PacketOpcode::U8(Opcode::ACHIEVEMENT_MESSAGE_EVENT_HAPPENED) => {
                vec![Box::new(achievement::Handler)]
            }
            PacketOpcode::U8(Opcode::UPDATE_TOWER_SHIELD_STRENGTHS) => {
                vec![Box::new(shields::Handler)]
            }
            PacketOpcode::U8(Opcode::MOON_LORD_HORROR) => vec![Box::new(moon_lord::Handler)],
            PacketOpcode::U8(Opcode::TOGGLE_PARTY) => vec![Box::new(party::Handler)],
            PacketOpcode::U8(Opcode::CRYSTAL_INVASION_START) => vec![Box::new(crystal::Handler)],
            PacketOpcode::U8(Opcode::CRYSTAL_INVASION_WIPE) => vec![Box::new(wipe::Handler)],
            PacketOpcode::U8(Opcode::CRYSTAL_INVASION_SEND_WAIT_TIME) => {
                vec![Box::new(next_wave::Handler)]
            }
            PacketOpcode::U8(Opcode::LAND_GOLF_BALL_IN_CUP) => vec![Box::new(golf::Handler)],
            PacketOpcode::U8(Opcode::SYNC_CAVERN_MONSTER_TYPE) => {
                vec![Box::new(cavern_types::Handler)]
            }
            PacketOpcode::U8(Opcode::SET_MISC_EVENT_VALUES) => {
                vec![Box::new(event_values::Handler)]
            }
            PacketOpcode::U8(Opcode::CRYSTAL_INVASION_REQUESTED_TO_SKIP_WAIT_TIME) => {
                vec![Box::new(skip_wait::Handler)]
            }
            PacketOpcode::U8(Opcode::REQUEST_QUEST_EFFECT) => vec![Box::new(quest_effect::Handler)],
            PacketOpcode::U32(Module::NET_BESTIARY) => vec![Box::new(bestiary::Handler)],
            PacketOpcode::U32(Module::NET_BANNERS) => vec![Box::new(banners::Handler)],
            _ => vec![],
        })
    }
}

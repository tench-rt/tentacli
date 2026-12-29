mod create_weather;
mod play_effect;
mod play_effect_with_data;
mod play_music;
mod sound;
mod sound_at;
mod types;

use crate::client::prelude::*;
use crate::plugins::games::mindustry::opcodes::Opcode;

pub(super) struct EffectProcessor;

impl Processor for EffectProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::EFFECT) | PacketOpcode::U8(Opcode::EFFECT_RELIABLE) => {
                vec![Box::new(play_effect::Handler)]
            }
            PacketOpcode::U8(Opcode::EFFECT_2) => vec![Box::new(play_effect_with_data::Handler)],
            PacketOpcode::U8(Opcode::SOUND) => vec![Box::new(sound::Handler)],
            PacketOpcode::U8(Opcode::SOUND_AT) => vec![Box::new(sound_at::Handler)],
            PacketOpcode::U8(Opcode::PLAY_MUSIC) => vec![Box::new(play_music::Handler)],
            PacketOpcode::U8(Opcode::CREATE_WEATHER) => vec![Box::new(create_weather::Handler)],
            _ => vec![],
        })
    }
}

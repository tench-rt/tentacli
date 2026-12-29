mod ambience;
mod instrument;
mod item_sound;
mod lucy;
mod map_ping;
mod particles;
mod smoke;
mod sound;
mod special;

use crate::client::prelude::*;
use crate::plugins::games::terraria::opcodes::{Module, Opcode};

pub(super) struct EffectProcessor;

impl Processor for EffectProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::INSTRUMENT_SOUND) => vec![Box::new(instrument::Handler)],
            PacketOpcode::U8(Opcode::POOF_OF_SMOKE) => vec![Box::new(smoke::Handler)],
            PacketOpcode::U8(Opcode::SPECIAL_FX) => vec![Box::new(special::Handler)],
            PacketOpcode::U8(Opcode::PLAY_LEGACY_SOUND) => vec![Box::new(sound::Handler)],
            PacketOpcode::U8(Opcode::REQUEST_LUCY_POPUP) => vec![Box::new(lucy::Handler)],
            PacketOpcode::U8(Opcode::ITEM_USE_SOUND) => vec![Box::new(item_sound::Handler)],
            PacketOpcode::U32(Module::NET_PING) => vec![Box::new(map_ping::Handler)],
            PacketOpcode::U32(Module::NET_AMBIENCE) => vec![Box::new(ambience::Handler)],
            PacketOpcode::U32(Module::NET_PARTICLES) => vec![Box::new(particles::Handler)],
            _ => vec![],
        })
    }
}

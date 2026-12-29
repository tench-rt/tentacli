mod ambient;
mod crosshair;
mod director;
mod event;
mod fade;
mod particle;
mod reliable_event;
mod room;
mod sound;
mod stop_sound;
mod temporary;
mod weapon_animation;

use crate::client::prelude::*;
use crate::plugins::games::cs16::goldsrc::opcodes::Service as Opcode;

pub struct EffectsProcessor;

impl Processor for EffectsProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let PacketOpcode::U8(code) = opcode else {
            return Ok(vec![]);
        };
        Ok(match *code {
            Opcode::SVC_SOUND => vec![Box::new(sound::Handler)],
            Opcode::SVC_STOPSOUND => vec![Box::new(stop_sound::Handler)],
            Opcode::SVC_SPAWNSTATICSOUND => vec![Box::new(ambient::Handler)],
            Opcode::SVC_PARTICLE => vec![Box::new(particle::Handler)],
            Opcode::SVC_EVENT => vec![Box::new(event::Handler)],
            Opcode::SVC_EVENT_RELIABLE => vec![Box::new(reliable_event::Handler)],
            Opcode::SVC_TEMP_ENTITY => vec![Box::new(temporary::Handler)],
            Opcode::SVC_DIRECTOR => vec![Box::new(director::Handler)],
            Opcode::SVC_ROOMTYPE => vec![Box::new(room::Handler)],
            Opcode::SVC_CROSSHAIRANGLE => vec![Box::new(crosshair::Handler)],
            Opcode::SVC_WEAPONANIM => vec![Box::new(weapon_animation::Handler)],
            Opcode::SVC_SOUNDFADE => vec![Box::new(fade::Handler)],
            _ => vec![],
        })
    }
}

mod activate;
mod anim_play;
mod attach;
mod console;
mod container;
mod delete;
mod dialogue;
mod door_destination;
mod door_state;
mod hit;
mod lock;
mod miscellaneous;
mod movement;
mod music;
mod place;
mod restock;
mod rotate;
mod scale;
mod script_local;
mod script_member;
mod sound;
mod spawn;
mod state;
mod trap;
mod types;
mod video;

use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct ObjectProcessor;

impl Processor for ObjectProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match u8::try_from(opcode)? {
            Opcode::ID_OBJECT_ACTIVATE => vec![Box::new(activate::Handler)],
            Opcode::ID_OBJECT_ANIM_PLAY => vec![Box::new(anim_play::Handler)],
            Opcode::ID_OBJECT_ATTACH => vec![Box::new(attach::Handler)],
            Opcode::ID_CONSOLE_COMMAND => vec![Box::new(console::Handler)],
            Opcode::ID_CONTAINER => vec![Box::new(container::Handler)],
            Opcode::ID_OBJECT_DELETE => vec![Box::new(delete::Handler)],
            Opcode::ID_OBJECT_DIALOGUE_CHOICE => vec![Box::new(dialogue::Handler)],
            Opcode::ID_DOOR_DESTINATION => vec![Box::new(door_destination::Handler)],
            Opcode::ID_DOOR_STATE => vec![Box::new(door_state::Handler)],
            Opcode::ID_OBJECT_HIT => vec![Box::new(hit::Handler)],
            Opcode::ID_OBJECT_LOCK => vec![Box::new(lock::Handler)],
            Opcode::ID_OBJECT_MISCELLANEOUS => vec![Box::new(miscellaneous::Handler)],
            Opcode::ID_OBJECT_MOVE => vec![Box::new(movement::Handler)],
            Opcode::ID_MUSIC_PLAY => vec![Box::new(music::Handler)],
            Opcode::ID_OBJECT_PLACE => vec![Box::new(place::Handler)],
            Opcode::ID_OBJECT_RESTOCK => vec![Box::new(restock::Handler)],
            Opcode::ID_SCRIPT_MEMBER_SHORT => vec![Box::new(script_member::Handler)],
            Opcode::ID_OBJECT_ROTATE => vec![Box::new(rotate::Handler)],
            Opcode::ID_OBJECT_SCALE => vec![Box::new(scale::Handler)],
            Opcode::ID_CLIENT_SCRIPT_LOCAL => vec![Box::new(script_local::Handler)],
            Opcode::ID_OBJECT_SOUND => vec![Box::new(sound::Handler)],
            Opcode::ID_OBJECT_SPAWN => vec![Box::new(spawn::Handler)],
            Opcode::ID_OBJECT_STATE => vec![Box::new(state::Handler)],
            Opcode::ID_OBJECT_TRAP => vec![Box::new(trap::Handler)],
            Opcode::ID_VIDEO_PLAY => vec![Box::new(video::Handler)],
            _ => vec![],
        })
    }
}

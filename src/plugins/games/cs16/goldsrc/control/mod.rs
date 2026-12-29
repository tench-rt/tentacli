mod add_yaw;
mod cd_track;
mod center_print;
mod client_data;
mod console;
mod cvar_query;
mod empty;
mod end_text;
mod intermission;
mod legacy;
mod level_marker;
mod numbered_cvar_query;
mod pause;
mod pings;
mod restore;
mod script_notice;
mod time;
mod time_scale;
mod view;
mod view_angles;
mod voice;
mod voice_init;

use crate::client::prelude::*;
use crate::plugins::games::cs16::goldsrc::opcodes::Service as Opcode;

pub struct ControlProcessor;

impl Processor for ControlProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let PacketOpcode::U8(code) = opcode else {
            return Ok(vec![]);
        };
        Ok(match *code {
            Opcode::SVC_NOP | Opcode::SVC_CHOKE => vec![Box::new(empty::Handler)],
            Opcode::SVC_CLIENTDATA => vec![Box::new(client_data::Handler)],
            Opcode::SVC_TIME => vec![Box::new(time::Handler)],
            Opcode::SVC_PINGS => vec![Box::new(pings::Handler)],
            Opcode::SVC_PRINT => vec![Box::new(console::Handler)],
            Opcode::SVC_CENTERPRINT => vec![Box::new(center_print::Handler)],
            Opcode::SVC_SETPAUSE => vec![Box::new(pause::Handler)],
            Opcode::SVC_TIMESCALE => vec![Box::new(time_scale::Handler)],
            Opcode::SVC_SETVIEW => vec![Box::new(view::Handler)],
            Opcode::SVC_SETANGLE => vec![Box::new(view_angles::Handler)],
            Opcode::SVC_ADDANGLE => vec![Box::new(add_yaw::Handler)],
            Opcode::SVC_CDTRACK => vec![Box::new(cd_track::Handler)],
            Opcode::SVC_VOICEINIT => vec![Box::new(voice_init::Handler)],
            Opcode::SVC_VOICEDATA => vec![Box::new(voice::Handler)],
            Opcode::SVC_SENDCVARVALUE => vec![Box::new(cvar_query::Handler)],
            Opcode::SVC_SENDCVARVALUE2 => vec![Box::new(numbered_cvar_query::Handler)],
            Opcode::SVC_EXEC => vec![Box::new(script_notice::Handler)],
            Opcode::SVC_RESTORE => vec![Box::new(restore::Handler)],
            Opcode::SVC_INTERMISSION => vec![Box::new(intermission::Handler)],
            Opcode::SVC_FINALE | Opcode::SVC_CUTSCENE => vec![Box::new(end_text::Handler)],
            Opcode::SVC_KILLEDMONSTER | Opcode::SVC_FOUNDSECRET => {
                vec![Box::new(level_marker::Handler)]
            }
            Opcode::SVC_DAMAGE | Opcode::SVC_SPAWNSTATIC => vec![Box::new(legacy::Handler)],
            _ => vec![],
        })
    }
}

mod ack;
mod debug;
mod finished;
mod hello;
mod host;
mod initial_spawn;
mod kick;
mod password;
mod ping;
mod player_info;
mod server_info;
mod status_text;
mod types;

pub(super) use hello::Hello;
pub(super) use types::{Live, Phase};

use crate::client::prelude::*;
use crate::plugins::games::terraria::opcodes::Opcode;

pub(super) struct ConnectionProcessor;

impl Processor for ConnectionProcessor {
    fn init(&mut self, ctx: &mut CtxMap) -> anyhow::Result<()> {
        ctx.entry::<super::objects::World>().or_default().reset();
        Ok(())
    }

    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::DEV_COMMANDS) => vec![Box::new(debug::Handler)],
            PacketOpcode::U8(Opcode::KICK) => vec![Box::new(kick::Handler)],
            PacketOpcode::U8(Opcode::PLAYER_INFO) => vec![Box::new(player_info::Handler)],
            PacketOpcode::U8(Opcode::STATUS_TEXT_SIZE) => vec![Box::new(status_text::Handler)],
            PacketOpcode::U8(Opcode::REQUEST_PASSWORD) => vec![Box::new(password::Handler)],
            PacketOpcode::U8(Opcode::INITIAL_SPAWN) => vec![Box::new(initial_spawn::Handler)],
            PacketOpcode::U8(Opcode::FINISHED_CONNECTING_TO_SERVER) => {
                vec![Box::new(finished::Handler)]
            }
            PacketOpcode::U8(Opcode::SET_COUNTS_AS_HOST_FOR_GAMEPLAY) => {
                vec![Box::new(host::Handler)]
            }
            PacketOpcode::U8(Opcode::PING) => vec![Box::new(ping::Handler)],
            PacketOpcode::U8(Opcode::SERVER_INFO) => vec![Box::new(server_info::Handler)],
            PacketOpcode::U8(Opcode::CUSTOM_SERVER_ACK) => vec![Box::new(ack::Handler)],
            _ => vec![],
        })
    }
}

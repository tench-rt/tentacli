mod clear_objectives;
mod client_binary_packet;
mod client_logic_data;
mod client_packet;
mod complete_objective;
mod researched;
mod server_binary_packet;
mod server_packet;
mod set_flag;
mod set_objectives;
mod set_rule;
mod set_rules;
mod sync_variable;
mod types;
mod update_game_over;

use crate::client::prelude::*;
use crate::plugins::games::mindustry::opcodes::Opcode;

pub(super) struct RulesProcessor;

impl Processor for RulesProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::UPDATE_GAME_OVER) => vec![Box::new(update_game_over::Handler)],
            PacketOpcode::U8(Opcode::SET_FLAG) => vec![Box::new(set_flag::Handler)],
            PacketOpcode::U8(Opcode::SET_RULE) => vec![Box::new(set_rule::Handler)],
            PacketOpcode::U8(Opcode::SET_RULES) => vec![Box::new(set_rules::Handler)],
            PacketOpcode::U8(Opcode::SET_OBJECTIVES) => vec![Box::new(set_objectives::Handler)],
            PacketOpcode::U8(Opcode::COMPLETE_OBJECTIVE) => {
                vec![Box::new(complete_objective::Handler)]
            }
            PacketOpcode::U8(Opcode::RESEARCHED) => vec![Box::new(researched::Handler)],
            PacketOpcode::U8(Opcode::SYNC_VARIABLE) => vec![Box::new(sync_variable::Handler)],
            PacketOpcode::U8(Opcode::CLIENT_LOGIC_DATA_RELIABLE)
            | PacketOpcode::U8(Opcode::CLIENT_LOGIC_DATA_UNRELIABLE) => {
                vec![Box::new(client_logic_data::Handler)]
            }
            PacketOpcode::U8(Opcode::CLIENT_PACKET_RELIABLE)
            | PacketOpcode::U8(Opcode::CLIENT_PACKET_UNRELIABLE) => {
                vec![Box::new(client_packet::Handler)]
            }
            PacketOpcode::U8(Opcode::SERVER_PACKET_RELIABLE)
            | PacketOpcode::U8(Opcode::SERVER_PACKET_UNRELIABLE) => {
                vec![Box::new(server_packet::Handler)]
            }
            PacketOpcode::U8(Opcode::CLIENT_BINARY_PACKET_RELIABLE)
            | PacketOpcode::U8(Opcode::CLIENT_BINARY_PACKET_UNRELIABLE) => {
                vec![Box::new(client_binary_packet::Handler)]
            }
            PacketOpcode::U8(Opcode::SERVER_BINARY_PACKET_RELIABLE)
            | PacketOpcode::U8(Opcode::SERVER_BINARY_PACKET_UNRELIABLE) => {
                vec![Box::new(server_binary_packet::Handler)]
            }
            PacketOpcode::U8(Opcode::CLEAR_OBJECTIVES) => vec![Box::new(clear_objectives::Handler)],
            _ => vec![],
        })
    }
}

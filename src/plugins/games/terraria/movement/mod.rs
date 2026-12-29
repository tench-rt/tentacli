mod controls;
mod npc_portal;
mod player_portal;
mod request_teleport;
mod teleport;

use crate::client::prelude::*;
use crate::plugins::games::terraria::opcodes::Opcode;

pub(super) struct MovementProcessor;

impl Processor for MovementProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::PLAYER_CONTROLS) => vec![Box::new(controls::Handler)],
            PacketOpcode::U8(Opcode::TELEPORT_ENTITY) => vec![Box::new(teleport::Handler)],
            PacketOpcode::U8(Opcode::REQUEST_TELEPORTATION_BY_SERVER) => {
                vec![Box::new(request_teleport::Handler)]
            }
            PacketOpcode::U8(Opcode::TELEPORT_PLAYER_THROUGH_PORTAL) => {
                vec![Box::new(player_portal::Handler)]
            }
            PacketOpcode::U8(Opcode::TELEPORT_NPC_THROUGH_PORTAL) => {
                vec![Box::new(npc_portal::Handler)]
            }
            _ => vec![],
        })
    }
}

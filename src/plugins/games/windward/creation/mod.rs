mod building;
mod effect;
mod legacy_npc;
mod legacy_ship;
mod legacy_town;
mod moving;
mod npc;
mod placed;
mod prefab;
mod projectile;
mod sand;
mod ship;
mod town;
mod types;

use crate::client::prelude::*;
use crate::plugins::games::windward::opcodes::Create;

pub(super) struct CreationProcessor;

impl Processor for CreationProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U16(Create::PREFAB) => vec![Box::new(prefab::Handler)],
            PacketOpcode::U16(Create::PLACED_PREFAB) => vec![Box::new(placed::Handler)],
            PacketOpcode::U16(Create::MOVING_PREFAB) => vec![Box::new(moving::Handler)],
            PacketOpcode::U16(Create::PLAYER_SHIP) => vec![Box::new(ship::Handler)],
            PacketOpcode::U16(Create::PLAYER_SHIP_LEGACY) => vec![Box::new(legacy_ship::Handler)],
            PacketOpcode::U16(Create::NPC_SHIP) => vec![Box::new(npc::Handler)],
            PacketOpcode::U16(Create::NPC_SHIP_LEGACY) => vec![Box::new(legacy_npc::Handler)],
            PacketOpcode::U16(Create::TOWN) => vec![Box::new(town::Handler)],
            PacketOpcode::U16(Create::TOWN_LEGACY) => vec![Box::new(legacy_town::Handler)],
            PacketOpcode::U16(Create::BUILDING) => vec![Box::new(building::Handler)],
            PacketOpcode::U16(Create::CLEAR_SAND) => vec![Box::new(sand::Handler)],
            PacketOpcode::U16(Create::PROJECTILE_EFFECT) => vec![Box::new(projectile::Handler)],
            PacketOpcode::U16(Create::UNIT_EFFECT) => vec![Box::new(effect::Handler)],
            _ => vec![],
        })
    }
}

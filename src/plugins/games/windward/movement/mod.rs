mod air;
mod axes;
mod body;
mod clock;
mod land;
mod ship;
mod state;
mod vehicle;

use crate::client::prelude::*;
use crate::plugins::games::windward::opcodes::{Call, Method};

pub(super) struct MovementProcessor;

impl Processor for MovementProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Call::SHIP_MOVE) => vec![Box::new(ship::Handler)],
            PacketOpcode::U8(Call::LAND_MOVE) => vec![Box::new(land::Handler)],
            PacketOpcode::U8(Call::AIR_MOVE) => vec![Box::new(air::Handler)],
            PacketOpcode::U8(Call::VEHICLE_MOVE) => vec![Box::new(vehicle::Handler)],
            PacketOpcode::U8(Call::RIGID_BODY) => vec![Box::new(body::Handler)],
            PacketOpcode::U8(Call::STEERING) => vec![Box::new(axes::Handler)],
            PacketOpcode::Text(name) => match name.as_str() {
                Method::STATE => vec![Box::new(state::Handler)],
                Method::SHIP_TIME => vec![Box::new(clock::Handler)],
                _ => vec![],
            },
            _ => vec![],
        })
    }
}

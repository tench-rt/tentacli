mod level;
mod lock;
mod noise;
mod options;
mod raid;
mod ready;
mod region;
mod reward;
mod start;
mod state;
mod types;
mod war;
mod war_end;
mod war_start;
mod war_state;
mod wind;
mod world_map;
mod zone_data;

use crate::client::prelude::*;
use crate::plugins::games::windward::opcodes::Method;

pub(super) struct MapProcessor;

impl Processor for MapProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::Text(name) => match name.as_str() {
                Method::MAP => vec![Box::new(world_map::Handler)],
                Method::OBJECT_DATA => vec![Box::new(state::Handler)],
                Method::REGION => vec![Box::new(region::Handler)],
                Method::OPTIONS => vec![Box::new(options::Handler)],
                Method::MAP_LOCK => vec![Box::new(lock::Handler)],
                Method::ZONE_DATA => vec![Box::new(zone_data::Handler)],
                Method::WIND => vec![Box::new(wind::Handler)],
                Method::LEVEL => vec![Box::new(level::Handler)],
                Method::NOISE => vec![Box::new(noise::Handler)],
                Method::REWARD => vec![Box::new(reward::Handler)],
                Method::READY => vec![Box::new(ready::Handler)],
                Method::START_TIME => vec![Box::new(start::Handler)],
                Method::RAID => vec![Box::new(raid::Handler)],
                Method::WAR => vec![Box::new(war::Handler)],
                Method::WAR_START => vec![Box::new(war_start::Handler)],
                Method::WAR_END => vec![Box::new(war_end::Handler)],
                Method::WAR_STATE => vec![Box::new(war_state::Handler)],
                _ => vec![],
            },
            _ => vec![],
        })
    }
}

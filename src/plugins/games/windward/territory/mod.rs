mod capture;
mod control;
mod discovered;
mod faction;
mod legacy_capture;
mod legacy_market;
mod legacy_reset;
mod market;
mod name;
mod tasks;

use crate::client::prelude::*;
use crate::plugins::games::windward::opcodes::Method;

pub(super) struct TerritoryProcessor;

impl Processor for TerritoryProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::Text(name) => match name.as_str() {
                Method::FACTION => vec![Box::new(faction::Handler)],
                Method::RENAME => vec![Box::new(name::Handler)],
                Method::DISCOVERY => vec![Box::new(discovered::Handler)],
                Method::TOWN => vec![Box::new(market::Handler)],
                Method::TOWN_V1 => vec![Box::new(legacy_market::Handler)],
                Method::TOWN_V2 => vec![Box::new(legacy_reset::Handler)],
                Method::TOWN_PROGRESS => vec![Box::new(tasks::Handler)],
                Method::CAPTURE => vec![Box::new(capture::Handler)],
                Method::CAPTURE_LEGACY => vec![Box::new(legacy_capture::Handler)],
                Method::CONTROL => vec![Box::new(control::Handler)],
                _ => vec![],
            },
            _ => vec![],
        })
    }
}

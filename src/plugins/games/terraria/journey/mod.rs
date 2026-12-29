mod permissions;
mod powers;
mod report;
mod unlocks;

use crate::client::prelude::*;
use crate::plugins::games::terraria::opcodes::Module;

pub(super) struct JourneyProcessor;

impl Processor for JourneyProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U32(Module::NET_CREATIVE_UNLOCKS) => vec![Box::new(unlocks::Handler)],
            PacketOpcode::U32(Module::NET_CREATIVE_POWERS) => vec![Box::new(powers::Handler)],
            PacketOpcode::U32(Module::NET_CREATIVE_REPORT) => vec![Box::new(report::Handler)],
            PacketOpcode::U32(Module::NET_CREATIVE_PERMISSIONS) => {
                vec![Box::new(permissions::Handler)]
            }
            _ => vec![],
        })
    }
}

use crate::client::prelude::*;
use crate::plugins::games::uo::{config::Config, inspection::Inspector, protocol};

pub(super) struct RequestProcessor;

impl Processor for RequestProcessor {
    fn inspect_outgoing(&self, packet: &mut Packet, ctx: &CtxMap) -> anyhow::Result<()> {
        let PacketOpcode::U8(opcode) = packet.metadata.opcode else {
            return Ok(());
        };
        if !super::activity::is_request(opcode) {
            return Ok(());
        }
        let config = Config::get(ctx)?;
        // The frame reader sets a size-only JSON object before field decoding.
        if packet.metadata.offsets_info.is_empty() || packet.content.json.is_empty() {
            protocol::inspect(packet, config)?;
        }
        if let Some(inspector) = ctx.get::<Inspector>() {
            inspector.annotate(packet, config)?;
        }
        Ok(())
    }

    fn get_handlers(
        &mut self,
        _: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(vec![])
    }
}

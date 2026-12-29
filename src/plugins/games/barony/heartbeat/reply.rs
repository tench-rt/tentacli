use async_trait::async_trait;

use super::types::Probe;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

// PNGR returns the probe slot and sequence. Pair it with PNGU even if the request arrived
// inside a separately numbered SAFE envelope.
pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        frame::unpack(packet, Probe::unpack)?;
        Ok(vec![])
    }
}

pub(super) fn inspect(packet: &mut Packet) -> anyhow::Result<()> {
    frame::unpack(packet, Probe::unpack)?;
    Ok(())
}

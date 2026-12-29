use async_trait::async_trait;

use super::types::Stance;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

// SNEK changes the sneaking state of Stance.player. The host relays the same slot and state
// to other clients.
pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        frame::unpack(packet, Stance::unpack)?;
        Ok(vec![])
    }
}

pub(super) fn inspect(packet: &mut Packet) -> anyhow::Result<()> {
    frame::unpack(packet, Stance::unpack)?;
    Ok(())
}

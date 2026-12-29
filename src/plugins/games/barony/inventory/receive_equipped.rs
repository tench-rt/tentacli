use async_trait::async_trait;

use super::types::Receive;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

// ITEQ has the ITEM wire layout. The client can call useItem after itemPickup, so the tag
// distinguishes delivery with immediate use (net.cpp).
pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        frame::unpack(packet, Receive::unpack)?;
        Ok(vec![])
    }
}

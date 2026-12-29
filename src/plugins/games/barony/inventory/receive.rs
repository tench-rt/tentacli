use async_trait::async_trait;

use super::types::Receive;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

// ITEM adds the described stack to the local inventory. The owner UID travels with the stack
// even if the receiving player is different.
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

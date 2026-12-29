use async_trait::async_trait;

use super::types;
use crate::client::SharedContext;
use crate::client::prelude::*;

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        // Never follow a server-supplied redirect or execute console text.
        types::text(packet, "notice");
        Ok(vec![])
    }
}

use async_trait::async_trait;

use super::types::read_text;
use crate::client::SharedContext;
use crate::client::prelude::*;

// Connectionless status and info replies keep the text body as one field. Embedded newlines
// separate the info string from any player rows.
pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        read_text(packet)?;
        Ok(vec![])
    }
}

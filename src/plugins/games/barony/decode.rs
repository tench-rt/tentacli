//! Use the same typed layout on the live stream and when inspecting a TEN record.

use async_trait::async_trait;
use std::sync::Arc;
use tokio::sync::RwLock;

use super::frame;
use crate::client::prelude::*;

// Stateless handlers only need their layout. Lobby handlers also use
// the typed result of frame::unpack to maintain the live session.
pub(super) struct Decode(pub fn(&mut Packet) -> anyhow::Result<()>);

impl Decode {
    pub fn apply(&self, packet: &mut Packet) -> anyhow::Result<()> {
        frame::unpack(packet, self.0)?;
        Ok(())
    }
}

#[async_trait]
impl PacketHandler for Decode {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: Arc<RwLock<CtxMap>>,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        self.apply(packet)?;
        Ok(vec![])
    }
}

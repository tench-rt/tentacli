use async_trait::async_trait;

use super::types::Wall;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

// WALC fills the obstacle cell at Wall.tile_x/y. The client copies the floor tile at
// that same location into the obstacle layer.
pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        frame::unpack(packet, Wall::unpack)?;
        Ok(vec![])
    }
}

use async_trait::async_trait;

use crate::client::SharedContext;
use crate::client::prelude::*;

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        _: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        // A protocol disconnect is explicit. Retrying a dropped TCP socket
        // remains the network plugin's responsibility.
        Ok(super::reject("server ended the session"))
    }
}

use super::types;
use crate::client::{SharedContext, prelude::*};

pub(super) struct Handler;

#[async_trait::async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        ctx: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        // Edge regions on bounded maps can be smaller than 16 by 16.
        let bounds = ctx
            .read()
            .await
            .get::<types::Bounds>()
            .copied()
            .unwrap_or_default();
        super::super::decode::decode(packet, |d| {
            let hash = d.i32("level_hash")?;
            types::regions(d, bounds.for_level(hash))
        })?;
        Ok(vec![])
    }
}

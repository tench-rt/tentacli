use async_trait::async_trait;

use super::types::{Live, Phase};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::player;

// Message 49 has no body. It follows the sections and entity snapshot,
// even on servers where the announced section count was approximate.

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        _: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let mut ctx = context.write().await;
        let Some(live) = ctx.get_mut::<Live>() else {
            return Ok(vec![]);
        };
        let Phase::Sections(slot) = live.phase else {
            return Ok(vec![]);
        };
        live.phase = Phase::Spawned;
        Ok(vec![HandlerOutput::Packets(vec![player::spawn(slot)?])])
    }
}

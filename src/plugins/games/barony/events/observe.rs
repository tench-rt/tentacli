use async_trait::async_trait;

use super::{EventTracker, observation_time};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

// Runs after the opcode handler. The UID and changed fields come from the decoded body,
// including the inner packet when the transport wrapped it in SAFE.
pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let mut ctx = context.write().await;
        let now = observation_time(&mut ctx);
        if frame::describe(packet, ctx.get_mut::<EventTracker>(), now)? {
            // The tracker already committed the delta under this lock. Capture
            // pinned fields now, before another datagram can change the UID.
            crate::client::plugin::notify_observer(
                crate::plugins::games::barony::PLUGIN_LABEL,
                &ctx,
            );
        }
        Ok(vec![])
    }
}

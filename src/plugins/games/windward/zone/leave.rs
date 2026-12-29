use async_trait::async_trait;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::objects::{self, Key};

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        // A bare RESPONSE_LEAVE_CHANNEL precedes the replacement roster.
        packet.set_json("{}".into());
        objects::record(packet, context, |world, row| {
            if let Some(channel) = world.channel {
                world.remove(Key::Zone(channel), row, false);
            }
            world.leave();
        })
        .await
    }
}

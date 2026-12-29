use async_trait::async_trait;

use super::Profile;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::objects;

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        // A live join carries exactly one entry in the initial roster format.
        let profile = Profile::unpack(packet)?;
        objects::record(packet, context, |world, row| profile.observe(world, row)).await
    }
}

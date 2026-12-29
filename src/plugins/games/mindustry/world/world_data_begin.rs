use anyhow::Result;
use async_trait::async_trait;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::stream;
use crate::plugins::games::mindustry::world::World;

// NetClient.worldDataBegin invalidates the previous map. The next WorldStream supplies its
// replacement and the content IDs needed to resolve UDP snapshots.
pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(&mut self, _: &mut Packet, _: SharedContext) -> Result<Vec<HandlerOutput>> {
        Ok(vec![HandlerOutput::Requests(vec![Request::SetContext(
            Some(Box::new(|ctx| {
                ctx.insert(stream::Transfers::default());
                ctx.insert(World::default());
            })),
        )])])
    }
}

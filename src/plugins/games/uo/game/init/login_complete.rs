use async_trait::async_trait;

use super::super::InWorld;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::message;

// The shard sends this bodyless marker once the world is ready. LOGIN_CONFIRM provided the
// character serial and placement earlier.
pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        _: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        Ok(vec![
            HandlerOutput::Requests(vec![Request::SetContext(Some(Box::new(|ctx| {
                ctx.insert(InWorld);
            })))]),
            HandlerOutput::Requests(vec![Request::Ready]),
            message(MsgType::Success, "Entered the UO world".into()),
        ])
    }
}

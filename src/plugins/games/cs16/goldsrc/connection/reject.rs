use async_trait::async_trait;

use super::super::channel::Live;
use super::types;
use crate::client::SharedContext;
use crate::client::prelude::*;

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let reason = types::text(packet, "reason");
        // Only a pending challenge or connect can be refused. An old
        // connectionless rejection must never drop an established channel.
        if !context
            .read()
            .await
            .get::<Live>()
            .is_some_and(|live| !live.connected())
        {
            return Ok(vec![]);
        }
        Ok(vec![
            HandlerOutput::Messages(vec![Message {
                msg_type: MsgType::Error,
                text: format!("HLTV connection refused: {reason}"),
            }]),
            HandlerOutput::Requests(vec![Request::Disconnect(1)]),
        ])
    }
}

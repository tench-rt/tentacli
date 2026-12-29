use super::super::opcodes::Opcode;
use crate::client::{SharedContext, prelude::*};
use async_trait::async_trait;

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        // A server-initiated close can be a login timeout. Do not retry
        // a rejected session in a loop.
        packet.set_json("{}".into());
        Ok(vec![HandlerOutput::Requests(vec![Request::Disconnect(
            Opcode::ID_DISCONNECTION_NOTIFICATION.into(),
        )])])
    }
}

use async_trait::async_trait;

use super::types::Response;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::openarena::{Phase, Session};

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let mut session = Session::get(&*context.read().await)?.clone();
        // CL_ConnectionlessPacket compares this first word to the challenge supplied by the
        // server in challengeResponse.
        let response = Response::read(packet)?;
        // connectResponse echoes the server challenge. Only legacy servers can omit it.
        if session.phase != Phase::Connecting
            || response
                .challenge
                .is_some_and(|c| c as u32 != session.challenge)
            || (!session.config.game.legacy && response.challenge.is_none())
        {
            return Ok(vec![]);
        }
        session.phase = Phase::Connected;
        let reply = session.reply(false)?;
        Ok(session.outputs(reply, false))
    }
}

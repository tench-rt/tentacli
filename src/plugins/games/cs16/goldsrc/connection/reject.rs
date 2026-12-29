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
        let ctx = context.read().await;
        let Some(live) = ctx.get::<Live>().filter(|live| !live.connected()) else {
            return Ok(vec![]);
        };
        let mut text = format!("CS 1.6 connection refused: {reason}");
        if live.config.team.is_player()
            && (reason.eq_ignore_ascii_case("STEAM validation rejected")
                || reason.eq_ignore_ascii_case("STEAM verification rejected"))
        {
            text.push_str(". The server rejected the Steam login before team selection.");
            if live
                .config
                .host
                .parse::<std::net::SocketAddrV4>()
                .is_ok_and(|addr| addr.ip().is_loopback())
            {
                text.push_str(" Check the host's LAN settings. A second player may need a separate Steam account.");
            }
        }
        Ok(vec![
            HandlerOutput::Messages(vec![Message {
                msg_type: MsgType::Error,
                text,
            }]),
            HandlerOutput::Requests(vec![Request::Disconnect(1)]),
        ])
    }
}

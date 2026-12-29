use async_trait::async_trait;
use std::time::Duration;

use super::types::{Live, Phase};
use crate::client::SharedContext;
use crate::client::prelude::*;

// MessageBuffer case 12 enables broadcasts just before sending 129.
// The server times out a silent slot after 7,200 ticks (Main.DoUpdate).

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
        if live.phase != Phase::Spawned {
            return Ok(vec![]);
        }
        live.phase = Phase::Ready;
        let cancel = live.cancel.clone();
        let packets = live.packets.clone();
        let ping = super::ping::Ping.pack()?;
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = cancel.cancelled() => break,
                    _ = tokio::time::sleep(Duration::from_secs(30)) => {
                        if packets.send(vec![ping.clone()]).await.is_err() { break; }
                    }
                }
            }
        });
        Ok(vec![HandlerOutput::Requests(vec![Request::Ready])])
    }
}

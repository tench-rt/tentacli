use anyhow::{Context, Result};
use async_trait::async_trait;

use super::super::channel::{Command, Live, Phase};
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
    ) -> Result<Vec<HandlerOutput>> {
        // B carries the assigned user ID and the address seen by HLDS.
        // "new" is the first reliable command on the sequenced channel.
        types::text(packet, "connection");
        let mut ctx = context.write().await;
        let live = ctx.get_mut::<Live>().context("No GoldSrc connection")?;
        if live.phase != Phase::Connecting {
            return Ok(vec![]);
        }
        live.phase = Phase::Signon;
        live.channel.queue.push(Command::String("new".into()));
        Ok(vec![HandlerOutput::Packets(vec![live.channel.reply()])])
    }
}

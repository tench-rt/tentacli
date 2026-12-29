use anyhow::Result;
use async_trait::async_trait;

use super::super::processors::{Inspect, SharedLayout, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{Fields, Text, layout};

fn profile(f: &mut Fields, outgoing: bool) -> Result<()> {
    if outgoing {
        // A read request identifies a character. Mode 1 also carries the edit command and
        // updated UTF-16BE profile.
        let mode = f.u8("mode")?;
        f.u32("serial")?;
        if mode == 1 {
            layout!(f, command: u16, text: unicode16);
        }
    } else {
        layout!(
            f,
            serial: u32,
            // The reply switches encoding after the first NUL. The header uses bytes, then
            // footer and body use separately terminated UTF-16BE strings.
            header: terminated(Text::Utf8),
            footer: terminated(Text::Big),
            body: terminated(Text::Big)
        );
    }
    Ok(())
}

pub(super) struct Handler;

impl SharedLayout for Handler {
    fn fields(&self, f: &mut Fields, _: u8, outgoing: bool) -> anyhow::Result<()> {
        profile(f, outgoing)
    }
}

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let config = Config::shared(&*context.read().await)?.clone();
        self.decode(packet, &config)?;
        observe(packet, context, &config).await
    }
}

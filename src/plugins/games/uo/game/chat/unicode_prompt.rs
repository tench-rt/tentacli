use async_trait::async_trait;

use super::super::processors::{Inspect, SharedLayout, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{Fields, Text, layout};

pub(super) struct Handler;

impl SharedLayout for Handler {
    fn fields(&self, f: &mut Fields, _: u8, _: bool) -> anyhow::Result<()> {
        // The prompt and object IDs are echoed to tie the answer to the open dialog.
        layout!(f, serial: u32, prompt: u32);
        if !f.has("response") {
            return Ok(());
        }
        // Zero means cancellation. A reply includes a four-byte language tag before UTF-16LE
        // text, unlike the big-endian speech format.
        f.u32("response")?;
        layout!(f, language: fixed(4), text: remainder_text(Text::Little));
        Ok(())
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

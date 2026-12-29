use async_trait::async_trait;

use super::super::processors::{Inspect, SharedLayout, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) struct Handler;

impl SharedLayout for Handler {
    fn fields(&self, f: &mut Fields, _: u8, _: bool) -> anyhow::Result<()> {
        f.u32("serial")?;
        layout!(
            f,
            // Keep the earlier permission byte distinct from the writable flag. Both precede
            // the page capacity.
            legacy_writable: boolean,
            writable: boolean,
            pages: u16,
            // Each string carries a 16-bit byte count. The old 60/30-byte title and author
            // buffers are absent here.
            title: text16,
            author: text16
        );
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

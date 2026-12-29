use async_trait::async_trait;

use super::super::processors::{Inspect, SharedLayout, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) struct Handler;

impl SharedLayout for Handler {
    fn fields(&self, f: &mut Fields, _: u8, _: bool) -> anyhow::Result<()> {
        // The serial identifies the book used by subsequent page requests.
        f.u32("serial")?;
        layout!(
            f,
            // The edit permission is followed by a reserved byte. pages is the book capacity.
            writable: boolean,
            reserved: u8,
            pages: u16,
            // Older clients consume both padded buffers in full, even for an empty title or
            // author.
            title: fixed(60),
            author: fixed(30)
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

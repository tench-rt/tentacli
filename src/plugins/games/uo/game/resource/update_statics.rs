use async_trait::async_trait;

use super::super::processors::{Inspect, SharedLayout, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) struct Handler;

impl SharedLayout for Handler {
    fn fields(&self, f: &mut Fields, _: u8, _: bool) -> anyhow::Result<()> {
        // The block index selects an 8 × 8 map square. Header words use network byte order.
        f.u32("block")?;
        // Number of seven-byte static records following the extra header word.
        let count = f.count("count", 4, "items")?;
        f.u32("extra")?;
        f.list("items", count, |f| {
            // The embedded statics.mul entry switches to little endian for graphic and hue. X
            // and Y are offsets inside the block. Z is signed elevation.
            layout!(f, graphic: le16, x: u8, y: u8, z: i8, hue: le16);
            Ok(())
        })?;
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

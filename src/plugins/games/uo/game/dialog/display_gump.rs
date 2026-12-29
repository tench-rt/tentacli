use async_trait::async_trait;

use super::super::processors::{Inspect, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{self, layout};

pub(super) struct Handler;

impl Inspect for Handler {
    fn decode(&self, packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
        protocol::read(packet, |f, _| {
            // The serial and gump ID identify this dialog in the reply. X and Y are signed
            // screen coordinates.
            layout!(f, serial: u32, gump: u32, x: i32, y: i32);
            // The layout is byte text containing control instructions. Its text references
            // index the UTF-16BE line table that follows.
            f.text16("layout")?;
            // The unpacked variant uses a 16-bit line count. The compressed form uses 32
            // bits.
            let count = f.u16("line_count")?;
            f.list("lines", count.into(), |f| f.unicode16("text"))
        })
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

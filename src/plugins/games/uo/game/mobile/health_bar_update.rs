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
            // The update can end before a serial. Otherwise the serial selects the affected
            // mobile and count gives the number of three-byte overlays.
            if f.has("serial") {
                f.u32("serial")?;
                let count = f.u16("count")?;
                f.list("bars", count.into(), |f| {
                    // Kind 1 carries poison severity. Kind 2 toggles the yellow bar. Zero
                    // clears that overlay.
                    layout!(f, kind: u16, value: u8);
                    Ok(())
                })?;
            }
            Ok(())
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

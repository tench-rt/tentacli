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
            // The reported count may refer to occupied characters. Use the remaining complete
            // 60-byte slots after the reserved byte to preserve holes.
            f.u8("count")?;
            f.u8("reserved")?;
            // Some shards return the occupied count followed by all slots.
            f.records("slots", 60, |f| {
                // The second 30-byte C buffer is a legacy password field. The reader hides
                // its contents.
                layout!(f, name: fixed(30), password: secret(30));
                Ok(())
            })?;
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

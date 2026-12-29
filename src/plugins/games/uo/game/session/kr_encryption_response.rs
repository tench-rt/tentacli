use async_trait::async_trait;

use super::super::processors::{Inspect, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol;

pub(super) struct Handler;

impl Inspect for Handler {
    fn decode(&self, packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
        protocol::read(packet, |f, _| {
            // The KR negotiation is only inspected. Keep key material out of all views.
            for name in ["first", "second", "third", "fourth"] {
                // Only the final length has an extra reserved word in front of it.
                if name == "fourth" {
                    f.u32("reserved")?;
                }
                // Each size counts the following bytes and excludes the size word itself.
                let length = f.u32(&format!("{name}_length"))?;
                f.secret(name, length as usize)?;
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

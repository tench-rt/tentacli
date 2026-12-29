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
            // The serial identifies the container. The gump ID selects the window art, so two
            // bags can share a gump and still hold different items.
            layout!(f, serial: u32, gump: u16);
            // ContainerDisplayHS appends a type word after the original two fields.
            if f.has("container_type") {
                f.u16("container_type")?;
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

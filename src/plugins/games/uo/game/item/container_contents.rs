use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use super::super::processors::{Inspect, observe};
use super::types::{ContainerItem, GRID_VERSION};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Number of item records in this snapshot. Each record names its own container.
    count: u16,
    // From client 6.0.1.7 each item includes a grid byte between Y and the container serial.
    #[br(count = count, args { inner: (true,) })]
    items: Vec<ContainerItem>,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct LegacyContainerContents {
    count: u16,
    // Older records omit that byte. Reading it would shift every subsequent item.
    #[br(count = count, args { inner: (false,) })]
    items: Vec<ContainerItem>,
}

pub(super) struct Handler;

impl Inspect for Handler {
    fn decode(&self, packet: &mut Packet, config: &Config) -> anyhow::Result<()> {
        if config.game.version >= GRID_VERSION {
            Incoming::unpack(packet).map(drop)
        } else {
            LegacyContainerContents::unpack(packet).map(drop)
        }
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

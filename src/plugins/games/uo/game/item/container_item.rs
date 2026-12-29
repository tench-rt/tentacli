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
    // One stack update, with the grid index used by 6.0.1.7 and later. No count precedes it.
    #[br(args(true))]
    item: ContainerItem,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct LegacyContainerUpdate {
    // The legacy layout goes straight from container-relative Y to the parent serial.
    #[br(args(false))]
    item: ContainerItem,
}

pub(super) struct Handler;

impl Inspect for Handler {
    fn decode(&self, packet: &mut Packet, config: &Config) -> anyhow::Result<()> {
        if config.game.version >= GRID_VERSION {
            Incoming::unpack(packet).map(drop)
        } else {
            LegacyContainerUpdate::unpack(packet).map(drop)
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

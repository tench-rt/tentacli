use async_trait::async_trait;

use super::super::processors::{Inspect, observe};
use super::types::equipment;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;

// The extended mobile header inserts six bytes after notoriety. equipment() accounts for them
// before reading the first worn item serial.
pub(super) struct Handler;

impl Inspect for Handler {
    fn decode(&self, packet: &mut Packet, config: &Config) -> anyhow::Result<()> {
        equipment(packet, config)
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

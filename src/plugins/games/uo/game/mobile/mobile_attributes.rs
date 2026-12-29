use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use super::super::processors::{Inspect, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Serial of the affected mobile, a player or creature. Its body ID may change while this
    // serial stays the same.
    serial: u32,
    // Each resource is a maximum/current pair, starting with health. MobileStatus sends its
    // initial hit point pair in the opposite order.
    max_hits: u16,
    hits: u16,
    // Magic pool capacity followed by available mana.
    max_mana: u16,
    mana: u16,
    // Stamina capacity followed by the remaining points.
    max_stamina: u16,
    stamina: u16,
}

pub(super) struct Handler;

impl Inspect for Handler {
    fn decode(&self, packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
        Incoming::unpack(packet).map(drop)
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

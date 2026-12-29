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
    // Mobile whose health display changes. Hit point totals arrive separately.
    serial: u32,
    // Number of three-byte overlay records.
    count: u16,
    #[br(count = count)]
    bars: Vec<Bar>,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Bar {
    // 1 = poison indicator, 2 = yellow health bar.
    kind: u16,
    // For poison this is severity, with zero clearing the effect. For yellow it is an on/off
    // switch.
    value: u8,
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

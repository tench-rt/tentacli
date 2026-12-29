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
    // Rejected step number from MOVE_REQUEST.
    sequence: u8,
    // Authoritative position to restore after a denied step. Direction is between Y and the
    // signed Z byte.
    x: u16,
    y: u16,
    // Bits 0..2 select the compass heading (0 north, clockwise). Bit 7 is the running flag.
    direction: u8,
    z: i8,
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

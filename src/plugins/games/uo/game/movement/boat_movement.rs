use anyhow::Result;
use async_trait::async_trait;

use super::super::processors::{Inspect, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{self, Fields, layout};

fn boat(f: &mut Fields) -> Result<()> {
    // The first serial names the boat. Speed and direction describe travel while facing is
    // the bow heading, allowing a vessel to move sideways.
    layout!(f, serial: u32, speed: u8, direction: u8, facing: u8, x: u16, y: u16, z: i16);
    // Number of carried objects and mobiles that follow. Each supplies its own serial, map
    // X/Y and signed 16-bit elevation.
    let count = f.u16("count")?;
    f.list("entities", count.into(), |f| {
        layout!(f, serial: u32, x: u16, y: u16, z: i16);
        Ok(())
    })
}

pub(super) struct Handler;

impl Inspect for Handler {
    fn decode(&self, packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
        protocol::read(packet, |f, _| boat(f))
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

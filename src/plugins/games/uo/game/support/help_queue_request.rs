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
            // Keep the queue header, call ID and two object references distinct. The flags
            // are retained as a raw mask until specific bits are verified.
            layout!(
                f,
                queue_header: u32,
                id: u32,
                customer: u32,
                serial: u32,
                flags: mask(4, &[]),
                reserved: u16,
                // Region text ends before the call time in seconds. The following facet and signed
                // 32-bit coordinates locate the request.
                region: text16,
                call_seconds: u32,
                map: u16,
                x: i32,
                y: i32,
                z: i32,
                // The final ranking and reference fields belong to the support queue. They are
                // outside the map position.
                volume: i32,
                rank: i32,
                reference: i32,
                kind: u32
            );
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

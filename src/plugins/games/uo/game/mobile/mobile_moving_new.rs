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
            // Extended movement header. body_offset modifies the art ID. The status bits
            // match Mobile.flags in types.rs.
            layout!(
                f,
                serial: u32,
                body: u16,
                body_offset: i8,
                hue: u16,
                flags: u8,
                x: u16,
                y: u16,
                reserved: u16,
                // Low three bits select facing. Bit 7 means running. Signed elevation
                // follows.
                direction: u8,
                z: i8,
                // Keep the six extension bytes intact. Their individual meanings are not
                // established for this layout.
                extra: bytes(6)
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

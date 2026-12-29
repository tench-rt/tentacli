use anyhow::Result;
use async_trait::async_trait;

use super::super::processors::{Inspect, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{self, Fields, layout};

fn transfer(f: &mut Fields) -> Result<()> {
    // transfer_id identifies the transaction. Preserve the final 32-bit mask because the
    // individual transfer flags vary by implementation.
    layout!(f, marker: u32, transfer_id: u32, reserved: u32, flags: mask(4, &[]));
    f.until_zero("items", 0, |f| {
        // Each entry identifies an object and supplies a cliloc number plus a short text
        // argument. length and the one-byte string size are separate fields.
        layout!(f, serial: u32, length: u32, localized_text_id: u32, text: text8, delimiter: u16);
        Ok(())
    })
}

pub(super) struct Handler;

impl Inspect for Handler {
    fn decode(&self, packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
        protocol::read(packet, |f, _| transfer(f))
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

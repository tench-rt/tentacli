use anyhow::Result;
use async_trait::async_trait;

use super::super::processors::{Inspect, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{self, Fields, layout};

fn menu(f: &mut Fields) -> Result<()> {
    // The reply echoes the dialog serial and menu ID. A one-byte length precedes the
    // question.
    layout!(f, serial: u32, menu: u16, question: text8);
    // Number of buttons. Their wire order determines the index in MENU_RESPONSE.
    let count = f.u8("count")?;
    f.list("entries", count.into(), |f| {
        // Each button has an icon, a palette index and a separately sized caption.
        layout!(f, graphic: u16, hue: u16, text: text8);
        Ok(())
    })
}

pub(super) struct Handler;

impl Inspect for Handler {
    fn decode(&self, packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
        protocol::read(packet, |f, _| menu(f))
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

use async_trait::async_trait;

use super::super::processors::{Inspect, SharedLayout, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) struct Handler;

impl SharedLayout for Handler {
    fn fields(&self, f: &mut Fields, _: u8, outgoing: bool) -> anyhow::Result<()> {
        // The dye dialog and its reply echo the item serial. The last two words trade places
        // between the client selection and the server prompt.
        layout!(f, serial: u32);
        // Client sends art then chosen color. The incoming form carries color before art.
        if outgoing {
            layout!(f, graphic: u16, hue: hue);
        } else {
            layout!(f, hue: u16, graphic: u16);
        }
        Ok(())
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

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
            layout!(
                f,
                serial: u32,
                // Parent and button IDs are echoed with the dialog serial in the text reply.
                parent: u8,
                button: u8,
                text: text16,
                // Whether to offer a Cancel button. Style selects the input variant.
                cancel: boolean,
                style: u8,
                // Maximum input length. The following description has its own two-byte string size
                // (ClassicUO TextEntryDialog).
                limit: u32,
                description: text16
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

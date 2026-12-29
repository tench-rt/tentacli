use anyhow::Result;
use async_trait::async_trait;

use super::super::processors::{Inspect, SharedLayout, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{Fields, Text};

fn assist_version(f: &mut Fields, outgoing: bool) -> Result<()> {
    // ServUO reads a numeric version followed by the client name. ModernUO
    // also accepts assistant names without the four-byte version prefix.
    // Local discriminator for the outbound forms. A printable name can start immediately
    // after the header. Retain the numeric prefix when non-text bytes are present.
    let text_only = if f.reading() {
        let text = f.rest().strip_suffix(&[0]).unwrap_or(f.rest());
        !text.is_empty() && text.iter().all(|b| b.is_ascii_graphic() || *b == b' ')
    } else {
        f.has("assistant")
    };
    if outgoing && text_only {
        return f.remainder_text("assistant", Text::Utf8);
    }
    if f.has("version") {
        f.u32("version")?;
    }
    if f.has("client") {
        f.terminated("client", Text::Utf8)?;
    }
    Ok(())
}

pub(super) struct Handler;

impl SharedLayout for Handler {
    fn fields(&self, f: &mut Fields, _: u8, outgoing: bool) -> anyhow::Result<()> {
        assist_version(f, outgoing)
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

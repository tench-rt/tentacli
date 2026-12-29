use anyhow::Result;
use async_trait::async_trait;

use super::super::processors::{Inspect, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{self, Fields, Text, layout};

fn affix(f: &mut Fields) -> Result<()> {
    layout!(
        f,
        // Speaker or object serial. A system line can use 0xFFFFFFFF without a world object.
        serial: u32,
        graphic: u16,
        // Display category, e.g. 0 = regular, 2 = emote, 6 = label, 8 = whisper, 9 = yell.
        message_type: u8,
        // Text palette and Unicode font, followed by the cliloc number of the base template.
        hue: u16,
        font: u16,
        localized_text_id: u32,
        // Bit 0 places the affix before the translated text when set and after it when clear.
        // Bit 1 marks a system message.
        flags: u8,
        name: fixed(30),
        // The affix ends at a single NUL. The remaining arguments are UTF-16BE here, whereas
        // 0xC1 uses UTF-16LE.
        affix: terminated(Text::Utf8),
        arguments: remainder_text(Text::Big)
    );
    Ok(())
}

pub(super) struct Handler;

impl Inspect for Handler {
    fn decode(&self, packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
        protocol::read(packet, |f, _| affix(f))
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

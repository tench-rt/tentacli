use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use super::super::processors::{Inspect, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::fields::{FixedString, UnicodeString};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Speaker or object serial. A system line can use 0xFFFFFFFF without a world object.
    serial: u32,
    // Body or item graphic supplied with the speaker. This value can be shared by different
    // speakers.
    graphic: u16,
    // Display category, e.g. 0 = regular, 2 = emote, 6 = label, 8 = whisper, 9 = yell.
    message_type: u8,
    // Text color index. A change here does not recolor the speaker.
    hue: u16,
    // Unicode font index used to render the line from the client unifont files.
    font: u16,
    // Cliloc number of the localized template. Substitute tab-separated arguments into its
    // numbered placeholders.
    localized_text_id: u32,
    // Padded 30-byte speaker label, even when the message itself uses Unicode.
    name: FixedString<30>,
    // The UTF-16 argument list is little-endian even on this big-endian connection.
    #[br(little)]
    arguments: UnicodeString,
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

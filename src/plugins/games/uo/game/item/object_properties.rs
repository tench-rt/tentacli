use anyhow::Result;
use async_trait::async_trait;

use super::super::processors::{Inspect, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{self, Fields, Text, layout};

fn properties(f: &mut Fields) -> Result<()> {
    // Object property list (OPL). The hash is a cache revision for this serial, also
    // advertised in the shorter property-list notification.
    layout!(f, property_list_marker: u16, serial: u32, reserved: u16, properties_hash: u32);
    // ServUO ends 0xD6 with a zero 32-bit cliloc ID and no argument length.
    f.until_zero("properties", 4, |f| {
        // Cliloc number of the tooltip line. Substitute the following arguments into its
        // placeholders.
        f.u32("localized_text_id")?;
        // Byte count of the UTF-16LE arguments. The length word itself is big endian.
        let length = f.u16("arguments_bytes")?;
        f.text("arguments", length.into(), Text::Little)
    })
}

pub(super) struct Handler;

impl Inspect for Handler {
    fn decode(&self, packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
        protocol::read(packet, |f, _| properties(f))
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

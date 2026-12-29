use async_trait::async_trait;

use super::super::processors::{Inspect, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{self, Fields, Text, layout};

fn buff(f: &mut Fields) -> anyhow::Result<()> {
    // Serial names the affected mobile. The icon ID keys the buff in its status display.
    layout!(f, serial: u32, icon: u16);
    let count = f.u16("count")?;
    // Zero removes the icon. Some shards append a source word pair even for removal.
    if count == 0 {
        if f.has("source") {
            f.u32("source")?;
        }
        return Ok(());
    }
    f.list("effects", count.into(), |f| {
        layout!(
            f,
            source: u16,
            reserved: u16,
            icon: u16,
            // Position of this effect in the icon queue. Keep the following four flag bytes
            // raw.
            queue_index: u16,
            flags: mask(4, &[]),
            // Remaining duration in seconds, followed by three padding bytes before the text
            // IDs.
            duration_seconds: u16,
            padding: skip(3),
            // Cliloc numbers for the title, description and optional extra line. Each
            // argument list below belongs to one of these numbers.
            title: u32,
            description: u32,
            extra: u32
        );
        for key in [
            "title_arguments",
            "description_arguments",
            "extra_arguments",
        ] {
            // ServUO pub57 omits the third argument block on single buffs.
            if key == "extra_arguments" && count == 1 && f.rest().is_empty() {
                break;
            }
            // A two-byte presence flag precedes each NUL-terminated UTF-16LE argument string.
            if f.bool_field(&format!("{key}_present"), 2)? != 0 {
                anyhow::ensure!(f.rest().len() >= 2, "Missing buff arguments");
                if key == "title_arguments" && f.rest().starts_with(&[0, 0]) {
                    f.u16("separator")?;
                }
                f.terminated(key, Text::Little)?;
            }
        }
        Ok(())
    })
}

pub(super) struct Handler;

impl Inspect for Handler {
    fn decode(&self, packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
        protocol::read(packet, |f, _| buff(f))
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

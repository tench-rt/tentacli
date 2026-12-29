use anyhow::Result;
use async_trait::async_trait;

use super::super::processors::{Inspect, SharedLayout, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{Fields, Text, layout};

fn bulletin(f: &mut Fields, outgoing: bool) -> Result<()> {
    // The board serial identifies the container. Commands 1 and 2 add the serial of an
    // individual post for its header or full contents.
    let command = f.u8("command")?;
    f.u32("board")?;
    match command {
        0 => f.remainder_text("name", Text::Utf8)?,
        // parent links a reply to the original post. Each text8 string has its own one-byte
        // size.
        1 => layout!(f, serial: u32, parent: u32, poster: text8, subject: text8, date: text8),
        2 => {
            layout!(
                f,
                serial: u32,
                poster: text8,
                subject: text8,
                date: text8,
                // Body, hue and the following equipment pairs describe the author portrait.
                body: u16,
                hue: u16
            );
            let count = f.u8("equipment_count")?;
            f.list("equipment", count.into(), |f| {
                layout!(f, graphic: u16, hue: u16);
                Ok(())
            })?;
            bulletin_lines(f, false)?;
        }
        // These commands refer to one existing post. They carry no subject or message body.
        3 | 4 | 6 => layout!(f, serial: u32),
        5 => {
            // A new post can reference an earlier post by serial. The server assigns the new
            // post its own ID later.
            f.u32("parent")?;
            f.sized_text("subject", Text::Utf8, true, true)?;
            bulletin_lines(f, outgoing)?;
        }
        _ => f.tail("data")?,
    }
    Ok(())
}

fn bulletin_lines(f: &mut Fields, terminated: bool) -> Result<()> {
    // Line count occupies one byte. Each line also has an independent byte count.
    let count = f.count("line_count", 1, "lines")?;
    f.list("lines", count, |f| {
        f.sized_text("text", Text::Utf8, true, terminated)
    })
}

pub(super) struct Handler;

impl SharedLayout for Handler {
    fn fields(&self, f: &mut Fields, _: u8, outgoing: bool) -> anyhow::Result<()> {
        bulletin(f, outgoing)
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

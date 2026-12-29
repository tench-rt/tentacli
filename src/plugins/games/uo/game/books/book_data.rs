use anyhow::{Result, ensure};
use async_trait::async_trait;

use super::super::processors::{Inspect, SharedLayout, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{Fields, Text};

fn book_pages(f: &mut Fields) -> Result<()> {
    // World serial of the book. page_count counts page records in this message, even when
    // they cover only part of the book.
    f.u32("serial")?;
    let count = f.count("page_count", 2, "pages")?;
    f.list("pages", count, |f| {
        // Page number within the book. The following word normally counts NUL-terminated
        // lines.
        f.u16("page")?;
        // A client requests the contents of a page with the sentinel 0xFFFF.
        let lines = if !f.reading() && !f.has("lines") {
            f.u16("line_count")? as usize
        } else {
            f.count("line_count", 2, "lines")?
        };
        if lines != 0xFFFF {
            f.list("lines", lines, |f| f.terminated("text", Text::Utf8))?;
        }
        Ok(())
    })?;
    if f.has("terminator") {
        ensure!(f.u8("terminator")? == 0, "Invalid book terminator");
    }
    Ok(())
}

pub(super) struct Handler;

impl SharedLayout for Handler {
    fn fields(&self, f: &mut Fields, _: u8, _: bool) -> anyhow::Result<()> {
        book_pages(f)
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

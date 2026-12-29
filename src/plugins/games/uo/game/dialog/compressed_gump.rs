use anyhow::{Result, ensure};
use async_trait::async_trait;

use super::super::compression::inflate;
use super::super::processors::{Inspect, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{self, Fields, Text, layout};

fn gump_block(f: &mut Fields, name: &str) -> Result<Vec<u8>> {
    // Each of the layout and text sections has its own zlib block. A zero length omits the
    // entire block, including the expanded size word.
    let len = f.u32(&format!("{name}_compressed_length"))? as usize;
    if len == 0 {
        return Ok(Vec::new());
    }
    ensure!(len >= 4, "Invalid compressed gump length");
    // The compressed count includes this four-byte expanded size. Only the remaining len - 4
    // bytes belong to zlib (ServUO DisplayGumpPacked).
    let size = f.u32(&format!("{name}_length"))? as usize;
    f.expand(len - 4, |block| inflate(block, size))
}

pub(super) struct Handler;

impl Inspect for Handler {
    fn decode(&self, packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
        protocol::read(packet, |f, _| {
            // The serial and gump ID identify this dialog in the reply. X and Y are signed
            // screen coordinates.
            layout!(f, serial: u32, gump: u32, x: i32, y: i32);
            let layout = gump_block(f, "layout")?;
            f.record(
                "layout",
                f.position() - layout.len(),
                Text::Utf8.decode(&layout)?,
            );
            // Number of strings addressed by the layout. The text block has its own
            // independent byte count.
            let count = f.u32("line_count")? as usize;
            let bytes = gump_block(f, "text")?;
            let start = f.position() - bytes.len();
            ensure!(
                count <= bytes.len() / 2 && count <= u16::MAX as usize,
                "Invalid gump line count"
            );
            let mut lines = Fields::reader(&bytes);
            let mut values = Vec::new();
            for i in 0..count {
                // Each line starts with a count of UTF-16BE code units, so the byte span is
                // twice the declared length.
                let size = u16::from_be_bytes(lines.take(2)?.try_into()?) as usize;
                f.span(&format!("lines/{i}"), start + lines.position(), size * 2);
                values.push(Text::Big.decode(lines.take(size * 2)?)?);
            }
            ensure!(lines.rest().is_empty(), "Trailing gump text");
            f.record("lines", start, values);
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

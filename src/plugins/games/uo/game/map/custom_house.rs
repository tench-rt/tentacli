use anyhow::{Result, ensure};
use async_trait::async_trait;
use serde_json::json;

use super::super::compression::inflate;
use super::super::processors::{Inspect, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{self, Fields, layout};

fn house(f: &mut Fields) -> Result<()> {
    // Compression 0 stores tile records directly. Compression 3 splits the house into
    // independently compressed planes.
    let compression = f.u8("compression")?;
    // Serial identifies the house foundation. Use the revision to match cached designs for
    // this same house.
    layout!(f, response: boolean, serial: u32, revision: u32);
    // Total tile count and following buffer length use different units. Only the latter
    // bounds the compressed bytes.
    let tiles = f.u16("tile_count")?;
    let length = usize::from(f.u16("buffer_length")?);
    ensure!(length == f.rest().len(), "Invalid house buffer length");
    if compression == 0 {
        return f.list("tiles", tiles.into(), |f| {
            layout!(f, graphic: u16, x: i8, y: i8, z: i8);
            Ok(())
        });
    }
    ensure!(
        compression == 3,
        "Unsupported house compression {compression}"
    );
    let count = f.u8("plane_count")?;
    f.list("planes", count.into(), |f| {
        let plane_start = f.position();
        // High nibble selects the record layout. Low nibble identifies the design level.
        let plane = f.u8("plane")?;
        let low_size = f.u8("size_low")? as usize;
        let low_length = f.u8("compressed_low")? as usize;
        // Two 12-bit sizes share this byte. Its upper nibble extends the expanded size and
        // its lower nibble extends the compressed size.
        let high = f.u8("high_bits")? as usize;
        let size = low_size | ((high & 0xF0) << 4);
        let length = low_length | ((high & 0x0F) << 8);
        let mode = plane >> 4;
        f.derived("mode", mode);
        f.bits("mode", plane_start, 0..4);
        f.derived("level", plane & 0x0F);
        f.bits("level", plane_start, 4..8);
        let start = f.position();
        let data = f.expand(length, |block| inflate(block, size))?;
        // Mode 0 stores art and signed X/Y/Z, 1 omits Z, 2 stores only art in grid order.
        let width = match mode {
            0 => 5, 1 => 4, 2 => 2,
            _ => anyhow::bail!("Invalid UO house plane mode"),
        };
        ensure!(size.is_multiple_of(width), "Partial house tile");
        let tiles: Vec<_> = data.chunks_exact(width).enumerate().map(|(i, row)| {
            let key = format!("tiles/{i}");
            let offset = start + i * width;
            f.span(&key, offset, width);
            if mode != 2 {
                f.span(&format!("{key}/graphic"), offset, 2);
                for (j, axis) in ["x", "y", "z"].iter().take(width - 2).enumerate() {
                    f.span(&format!("{key}/{axis}"), offset + 2 + j, 1);
                }
            }
            let graphic = u16::from_be_bytes([row[0], row[1]]);
            match mode {
                0 => json!({"graphic": graphic, "x": row[2] as i8, "y": row[3] as i8, "z": row[4] as i8}),
                1 => json!({"graphic": graphic, "x": row[2] as i8, "y": row[3] as i8}),
                _ => json!(graphic),
            }
        }).collect();
        f.record("tiles", start, tiles);
        Ok(())
    })
}

pub(super) struct Handler;

impl Inspect for Handler {
    fn decode(&self, packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
        protocol::read(packet, |f, _| house(f))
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

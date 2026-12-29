use anyhow::Result;
use async_trait::async_trait;

use super::super::processors::{Inspect, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::protocol::{self, Fields};

fn world_item(f: &mut Fields) -> Result<()> {
    // The high bits in the old object format indicate optional fields.
    // ClassicUO UpdateItem. Serial bit 31 adds a stack amount after the graphic. Mask it out
    // before looking up the item.
    let serial = f.u32("serial_flags")?;
    f.derived("serial", serial & 0x7FFF_FFFF);
    f.bits("serial", f.position() - 4, 1..32);
    let start = f.position();
    // Graphic bit 15 inserts an extra byte immediately after the base art ID.
    let graphic = f.u16("graphic_flags")?;
    let offset = if graphic & 0x8000 != 0 {
        f.u8("graphic_offset")?
    } else {
        0
    };
    f.record("graphic", start, (graphic & 0x7FFF) + u16::from(offset));
    f.bits("graphic", start, 1..(f.position() - start) * 8);
    if serial & 0x8000_0000 != 0 {
        f.u16("amount")?;
    }
    // X bit 15 inserts a light/direction byte before signed elevation. Y bits 15 and 14 add
    // hue and item flags after elevation. The lower bits are map coordinates.
    let x = f.u16("x_flags")?;
    let y = f.u16("y_flags")?;
    f.derived("x", x & 0x7FFF);
    f.bits("x", f.position() - 4, 1..16);
    f.derived("y", y & 0x3FFF);
    f.bits("y", f.position() - 2, 2..16);
    if x & 0x8000 != 0 {
        f.u8("light")?;
    }
    f.i8("z")?;
    if y & 0x8000 != 0 {
        f.u16("hue")?;
    }
    // ServUO Item.GetPacketFlags uses 0x80 for hidden and 0x20 for movable or forced property
    // display.
    if y & 0x4000 != 0 {
        f.u8("flags")?;
    }
    Ok(())
}

pub(super) struct Handler;

impl Inspect for Handler {
    fn decode(&self, packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
        protocol::read(packet, |f, _| world_item(f))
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

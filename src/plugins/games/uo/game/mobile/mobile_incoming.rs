use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use super::super::processors::{Inspect, observe};
use super::types::{Mobile, equipment};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Identity, appearance and position of the wearer. Each following equipment row belongs
    // to this serial.
    mobile: Mobile,
    // Ordered item records ending at the first zero serial. There is no item count.
    #[br(parse_with = binrw::helpers::until_exclusive(|item: &Equipment| item.serial == 0))]
    equipment: Vec<Equipment>,
    // until_exclusive already consumed the zero serial. Keep its own HEX range.
    #[br(calc = 0)]
    terminator: u32,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Equipment {
    // Worn item serial. The owning mobile is supplied by the surrounding record.
    serial: u32,
    // Equipped art ID. In this modern layout the high bit belongs to the ID itself.
    #[br(if(serial != 0))]
    graphic: u16,
    // Equipment slot on the wearer. For example, 1 is the one-handed weapon slot and 6 is the
    // head slot.
    #[br(if(serial != 0))]
    layer: u8,
    // Palette selector from hues.mul. Zero keeps the original artwork colors.
    #[br(if(serial != 0))]
    hue: u16,
}

pub(super) struct Handler;

impl Inspect for Handler {
    fn decode(&self, packet: &mut Packet, config: &Config) -> anyhow::Result<()> {
        // From 7.0.33.1 every equipped item includes a hue. Older clients
        // use the high bit of the graphic ID to signal the optional word.
        if config.game.version >= [7, 0, 33, 1] {
            Incoming::unpack(packet).map(drop)
        } else {
            equipment(packet, config)
        }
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

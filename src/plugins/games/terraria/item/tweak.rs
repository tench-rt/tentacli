use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // Only flagged stats change. Bit 7 appends another mask after the
    // shoot speed. Timing fields use ticks and shoot speed is pixels per tick.
    item_slot: u16,
    flags: u8,
    #[br(if(flags & 1 != 0))]
    rgba: Option<u32>,
    #[br(if(flags & 2 != 0))]
    damage: Option<u16>,
    #[br(if(flags & 4 != 0))]
    knockback: Option<f32>,
    #[br(if(flags & 8 != 0))]
    animation: Option<u16>,
    #[br(if(flags & 16 != 0))]
    use_time: Option<u16>,
    #[br(if(flags & 32 != 0))]
    projectile_type: Option<i16>,
    #[br(if(flags & 64 != 0))]
    shoot_speed: Option<f32>,
    #[br(if(flags & 128 != 0))]
    extra: Option<u8>,
    #[br(if(extra.unwrap_or(0) & 4 != 0))]
    scale: Option<f32>,
    #[br(if(extra.unwrap_or(0) & 8 != 0))]
    ammo: Option<i16>,
    #[br(if(extra.unwrap_or(0) & 16 != 0))]
    uses_ammo: Option<i16>,
    #[br(if(extra.unwrap_or(0) & 32 != 0))]
    not_ammo: Option<u8>,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let incoming = Incoming::unpack(packet)?;
        objects::record(packet, context, |world, row| {
            if let Some(changes) = row.as_object_mut() {
                changes.retain(|_, val| !val.is_null());
            }
            world.update(Key::Item(incoming.item_slot), row);
        })
        .await
    }
}

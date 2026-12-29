use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::catalog;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // ProjectileKey packs spawner in bits 0..7 (255 = server), index in
    // 8..17 and generation in 18..31. All 32 bits identify this projectile.
    key: u32,
    // Top left in world pixels, then pixels per simulation tick.
    x: f32,
    y: f32,
    velocity_x: f32,
    velocity_y: f32,
    projectile_type: i16,
    // Presence mask in wire order. Bit 2 adds an extension before AI values.
    flags: u8,
    #[br(if(flags & 4 != 0))]
    extra: Option<u8>,
    #[br(if(flags & 1 != 0))]
    ai_0: Option<f32>,
    #[br(if(flags & 2 != 0))]
    ai_1: Option<f32>,
    #[br(if(flags & 8 != 0))]
    banner: Option<u16>,
    #[br(if(flags & 16 != 0))]
    damage: Option<i16>,
    #[br(if(flags & 32 != 0))]
    knockback: Option<f32>,
    #[br(if(flags & 64 != 0))]
    original_damage: Option<i16>,
    // The third AI parameter comes after combat stats, unlike the first two.
    #[br(if(extra.unwrap_or(0) & 1 != 0))]
    ai_2: Option<f32>,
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
            let owner = incoming.key as u8;
            row["spawner"] = owner.into();
            row["index"] = ((incoming.key >> 8) & 1023).into();
            row["generation"] = (incoming.key >> 18).into();
            row["name"] = catalog::projectile(incoming.projectile_type).into();
            if owner != 255 {
                world.participant(Key::Player(owner), row);
            }
            world.update(Key::Projectile(incoming.key), row);
        })
        .await
    }
}

use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::catalog;
use crate::plugins::games::terraria::fields::{Half, VarInt};
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // LeashedEntity.NetModule: remove = 0, full = 1, partial = 2.
    // Full updates include the anchor tile. Type 1 is a kite, the other
    // registered prototypes in revision 329 are leashed critters.
    action: u8,
    slot: VarInt,
    #[br(if(action != 0))]
    prototype: Option<VarInt>,
    #[br(if(action == 1))]
    tile_x: Option<i16>,
    #[br(if(action == 1))]
    tile_y: Option<i16>,
    #[br(if(action == 1))]
    content_type: Option<VarInt>,
    #[br(if(action == 1 && prototype.is_some_and(|id| id.0 != 1)))]
    size: Option<[f32; 2]>,
    // Kites send absolute pixel positions and half-precision velocity.
    // Rotation around the screen Z axis is in 1/256 turns.
    #[br(if(prototype.is_some_and(|id| id.0 == 1)))]
    kite: Option<Kite>,
    // Critter positions are half-precision pixel offsets from the anchor
    // tile center. Their target offsets are in whole tiles.
    #[br(if(prototype.is_some_and(|id| id.0 != 1)))]
    critter: Option<Critter>,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Kite {
    x: f32,
    y: f32,
    velocity_x: Half,
    velocity_y: Half,
    rotation: u8,
    wind: f32,
    cloud_alpha: f32,
    time: f32,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Critter {
    dx: Half,
    dy: Half,
    faces_right: u8,
    seed: u32,
    wait_ticks: i16,
    state: u8,
    target_dx: i8,
    target_dy: i8,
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
            let key = Key::Leashed(incoming.slot.0);
            if incoming.action == 0 {
                world.remove(key, row, false);
                return;
            }
            if let Some(ty) = incoming
                .content_type
                .and_then(|id| i16::try_from(id.0).ok())
            {
                row["name"] = if incoming.kite.is_some() {
                    catalog::projectile(ty)
                } else {
                    catalog::npc(ty)
                }
                .into();
            }
            if let Some(kite) = incoming.kite {
                row["x"] = kite.x.into();
                row["y"] = kite.y.into();
            }
            if let Some(critter) = incoming.critter {
                let previous = world.get(key);
                let anchor = |value: Option<i16>, field: &str| {
                    value.map(f32::from).or_else(|| {
                        previous
                            .and_then(|old| old[field].as_f64())
                            .map(|v| v as f32)
                    })
                };
                if let Some(x) = anchor(incoming.tile_x, "tile_x") {
                    row["x"] = (x * 16.0 + 8.0 + critter.dx.value()).into();
                }
                if let Some(y) = anchor(incoming.tile_y, "tile_y") {
                    row["y"] = (y * 16.0 + 8.0 + critter.dy.value()).into();
                }
            }
            if let Some(map) = row.as_object_mut() {
                map.retain(|_, val| !val.is_null());
            }
            world.update(key, row);
        })
        .await
    }
}

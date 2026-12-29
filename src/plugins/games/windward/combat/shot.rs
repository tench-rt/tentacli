use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    calls::{self, Byte, Flag, Float, StringArg, Vector3},
    objects,
};

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    // GunnerCrew.OnFire2 uses a prefab path and enables critical-hit
    // particles for type 1. Velocity is in world units/s. Base damage
    // is a property of the projectile, not a confirmed hit.
    muzzle: Vector3,
    projectile_velocity: Vector3,
    damage: Float,
    critical: Byte,
    sound: Flag,
    projectile: StringArg,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        calls::arguments::<Arguments>(packet, 6)?;
        objects::record(packet, context, |world, row| {
            calls::update(world, row, "Unit");
        })
        .await
    }
}

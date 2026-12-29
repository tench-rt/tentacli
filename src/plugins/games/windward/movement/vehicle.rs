use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    calls::{self, Rotation, Vector3},
    objects,
};

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    // OnSyncVehicle uses Unity's quaternion XYZW, velocity in world
    // units per second and angular velocity in radians per second.
    position: Vector3,
    rotation: Rotation,
    velocity: Vector3,
    angular_velocity: Vector3,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        calls::arguments::<Arguments>(packet, 4)?;
        objects::record(packet, context, |world, row| {
            calls::position(row);
            calls::update(world, row, "Unit");
        })
        .await
    }
}

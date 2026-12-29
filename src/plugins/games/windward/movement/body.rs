use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    calls::{self, Vector3},
    objects,
};

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    // TNSyncRigidbody.OnSync sends Euler angles in degrees, followed by
    // linear and angular velocities in world units/s and radians/s.
    position: Vector3,
    euler: Vector3,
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

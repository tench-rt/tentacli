use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    calls::{self, Flag, Float, Rotation, Vector3},
    objects,
};

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    // Land-capable GameShip objects additionally tilt on slopes. The
    // quaternion is XYZW and the rigid-body velocity is in units per second.
    x: Float,
    z: Float,
    rotation: Rotation,
    velocity: Vector3,
    brake: Flag,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        calls::arguments::<Arguments>(packet, 5)?;
        objects::record(packet, context, |world, row| {
            calls::update(world, row, "Ship");
        })
        .await
    }
}

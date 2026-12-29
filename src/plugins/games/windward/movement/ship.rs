use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    calls::{self, Flag, Float, Vector3},
    objects,
};

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    // GameShip.SyncNow omits height at sea. X and Z are world units,
    // yaw is in degrees about Y and velocity is in world units per second.
    x: Float,
    z: Float,
    yaw: Float,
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

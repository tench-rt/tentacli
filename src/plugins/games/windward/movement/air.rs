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
    // GameAirShip.OnSyncShip includes altitude (Y), yaw in degrees about
    // Y, and the complete velocity vector in world units per second.
    position: Vector3,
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
        calls::arguments::<Arguments>(packet, 4)?;
        objects::record(packet, context, |world, row| {
            calls::position(row);
            calls::update(world, row, "Ship");
        })
        .await
    }
}

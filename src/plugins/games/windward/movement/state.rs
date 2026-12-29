use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    calls::{self, Flag, Rotation, Vector3},
    objects,
};

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    // SetState places a vehicle using the full world transform and
    // indicates whether the vehicle is currently active.
    position: Vector3,
    rotation: Rotation,
    active: Flag,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        calls::arguments::<Arguments>(packet, 3)?;
        objects::record(packet, context, |world, row| {
            calls::position(row);
            calls::update(world, row, "Unit");
        })
        .await
    }
}

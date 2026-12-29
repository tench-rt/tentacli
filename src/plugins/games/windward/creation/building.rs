use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    calls::{self, Float, Int, Vector3},
    objects,
};

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    // GameBuilding.OnCreateBuilding uses radius and border to flatten the
    // terrain in world units. The building rotates around Y in degrees.
    position: Vector3,
    yaw: Float,
    radius: Float,
    border: Float,
    faction_id: Int,
    construction: Float,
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
            calls::spawn(world, row, "Building");
        })
        .await
    }
}

use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    calls::{self, Float, Int, StringArg, Vector3},
    data::Data,
    objects,
};

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    // GameTown.OnCreateTown2 uses the dock's position and Y heading,
    // then a Vector3[] of building plots. The final founder may be null.
    // The creator can be the new host, not the owning faction.
    position: Vector3,
    dock_yaw: Float,
    building_spots: Data,
    faction_id: Int,
    unit_name: StringArg,
    resources: Data,
    town_size: Int,
    founder: Data,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        calls::arguments::<Arguments>(packet, 8)?;
        objects::record(packet, context, |world, row| {
            calls::spawn(world, row, "Town");
        })
        .await
    }
}

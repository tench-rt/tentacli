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
    // GameTown.OnCreateTown stops at starting size. Dock yaw is in
    // degrees around Y and resources are the local survey results.
    position: Vector3,
    dock_yaw: Float,
    building_spots: Data,
    faction_id: Int,
    unit_name: StringArg,
    resources: Data,
    town_size: Int,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        calls::arguments::<Arguments>(packet, 7)?;
        objects::record(packet, context, |world, row| {
            calls::spawn(world, row, "Town");
        })
        .await
    }
}

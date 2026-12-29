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
    // OnCreateOldNPC ends at level. Both combat multipliers default to
    // one. The heading is a world-space rotation about Y in degrees.
    unit_name: StringArg,
    faction_id: Int,
    position: Vector3,
    yaw: Float,
    stats: Data,
    level: Int,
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
            calls::spawn(world, row, "Ship");
        })
        .await
    }
}

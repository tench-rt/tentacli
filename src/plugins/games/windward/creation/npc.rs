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
    // OnCreateNPC spawns a named AI ship at XYZ with yaw in degrees.
    // NamedInt entries modify its stats. The two multipliers apply to
    // maximum hull/sails and weapon damage, not current health.
    unit_name: StringArg,
    faction_id: Int,
    position: Vector3,
    yaw: Float,
    stats: Data,
    level: Int,
    health_scale: Float,
    damage_scale: Float,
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
            calls::spawn(world, row, "Ship");
        })
        .await
    }
}

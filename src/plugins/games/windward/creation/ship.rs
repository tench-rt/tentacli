use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    avatar::Spawn,
    calls::{self, Float, Int, Vector3},
    objects,
};

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    // GameShip.OnCreateShip uses the creator's player ID for the captain.
    // Yaw is the angle in degrees around Unity's positive Y axis.
    position: Vector3,
    yaw: Float,
    faction_id: Int,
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
            super::types::player_ship(world, row);
            // The server echo is authoritative in both live and recorded
            // sessions. A later noRespawn rule only affects future spawns.
            if row["local"] == true && world.captain.is_some() && calls::uid(row) != 0 {
                world.spawn = Spawn::Afloat;
            }
        })
        .await
    }
}

use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    calls::{self, Flag, Float, Int, Vector3},
    objects,
};

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    // OnCreateEffect2 uses the source unit ID and a flag indicating that
    // the effect follows the unit. Duration is in game seconds.
    position: Vector3,
    strength: Float,
    duration: Float,
    source_id: Int,
    faction_id: Int,
    cling: Flag,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let args = calls::arguments::<Arguments>(packet, 6)?;
        objects::record(packet, context, |world, row| {
            calls::spawn(world, row, "Effect");
            world.participant(world.key(args.source_id.0 as u32), row);
        })
        .await
    }
}

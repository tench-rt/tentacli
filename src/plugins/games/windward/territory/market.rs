use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    calls::{self, Int, Long},
    data::Data,
    objects,
};

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    // GameTown.OnSyncTown3 uses typed TNet lists for local production,
    // demand, quests and stock. The reset uses serverTime / 1000.
    town_size: Int,
    production: Data,
    demand: Data,
    quests: Data,
    inventory: Data,
    reset_seconds: Long,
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
            calls::update(world, row, "Town");
        })
        .await
    }
}

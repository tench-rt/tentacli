use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    calls::{self, Int},
    data::Data,
    objects,
};

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    // The old OnSyncTown carried arrays and no reset time. Windward
    // 1706170 keeps an empty receiver for compatibility.
    town_size: Int,
    production: Data,
    demand: Data,
    quests: Data,
    inventory: Data,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        calls::arguments::<Arguments>(packet, 5)?;
        objects::record(packet, context, |world, row| {
            calls::target(world, row);
        })
        .await
    }
}

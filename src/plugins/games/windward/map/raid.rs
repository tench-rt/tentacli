use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    calls::{self, Long},
    objects,
};

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    // SetRaidTime uses TNManager.serverTime / 1000 for both endpoints.
    // These are seconds, unlike the war deadline.
    raid_start: Long,
    raid_end: Long,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        calls::arguments::<Arguments>(packet, 2)?;
        objects::record(packet, context, |world, row| {
            world.current_zone(row);
        })
        .await
    }
}

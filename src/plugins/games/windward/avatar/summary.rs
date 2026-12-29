use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    calls::{self, Int},
    objects,
};

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    // GamePlayer.OnSS replaces the seven counters shown on the summary
    // screen. Repeated reports contain totals for this player in the zone.
    total_damage: Int,
    total_repair: Int,
    captures: Int,
    defenses: Int,
    kills: Int,
    deaths: Int,
    reputation: Int,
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
            calls::update(world, row, "Player");
        })
        .await
    }
}

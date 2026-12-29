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
    // GameZone.StartWar can be broadcast from another channel. Its first
    // argument is the challenging faction, not the zone's host player.
    challenger: Int,
    channel_id: Int,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let args = calls::arguments::<Arguments>(packet, 2)?;
        objects::record(packet, context, |world, row| {
            row["war"] = true.into();
            world.zone(args.channel_id.0, row);
        })
        .await
    }
}

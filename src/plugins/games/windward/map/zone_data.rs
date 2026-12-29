use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    calls::{self, Int, StringArg},
    objects,
};

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    // GameWorld.RefreshZoneInfo broadcasts the zone ID, visible player
    // count and the same compact string as ResponseSetChannelData.
    channel_id: Int,
    population: Int,
    info: StringArg,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let args = calls::arguments::<Arguments>(packet, 3)?;
        objects::record(packet, context, |world, row| {
            super::super::zone::channel_info(row);
            world.zone(args.channel_id.0, row);
        })
        .await
    }
}

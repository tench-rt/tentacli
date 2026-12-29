use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    calls::{self, Float, UInt},
    objects,
};

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    // GameUnit.AdjustRFC uses signed fractions (negative for damage).
    // Zero source means no attacking unit. The owner applies thresholds and
    // buffs, so do not double-count this request and the following HP sync.
    health_delta: Float,
    secondary_delta: Float,
    source_id: UInt,
    threshold: Float,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let args = calls::arguments::<Arguments>(packet, 4)?;
        objects::record(packet, context, |world, row| {
            calls::update(world, row, "Unit");
            if args.source_id.0 != 0 {
                world.participant(world.key(args.source_id.0), row);
            }
        })
        .await
    }
}

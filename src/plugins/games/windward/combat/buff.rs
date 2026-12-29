use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    calls::{self, Float, StringArg, UInt},
    objects,
};

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    // GameUnit.OnAddBuff treats a negative duration as 3,600 seconds.
    // Source is a TNObject UID, independent of the forwarding player.
    buff_name: StringArg,
    strength: Float,
    duration: Float,
    source_id: UInt,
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

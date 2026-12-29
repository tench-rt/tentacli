use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{calls, data::Data, objects};

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    // GameConfig.SyncOptions sends the gameplay options as one DataNode.
    // The value of its root is the minimum compatible game version.
    options: Data,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        calls::arguments::<Arguments>(packet, 1)?;
        objects::record(packet, context, |world, row| {
            world.current_zone(row);
        })
        .await
    }
}

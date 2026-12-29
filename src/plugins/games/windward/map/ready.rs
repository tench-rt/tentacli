use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{avatar, calls, objects};

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    // GameZone.SetReady marks the end of terrain setup. The TNet join
    // finishes separately, after all saved calls.
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        calls::arguments::<Arguments>(packet, 0)?;
        objects::record(packet, context.clone(), |world, row| {
            row["terrain_ready"] = true.into();
            world.current_zone(row);
        })
        .await?;
        avatar::advance(&mut *context.write().await)
    }
}

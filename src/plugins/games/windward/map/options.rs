use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    avatar, calls,
    data::{Data, child},
    objects,
    zone::MAP,
};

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
        let args = calls::arguments::<Arguments>(packet, 1)?;
        objects::record(packet, context.clone(), |world, row| {
            // GameConfig.OnOptions accepts this fallback only on the map.
            if world.channel == Some(MAP) {
                world.map_ships = child(&args.options.value, "ships").and_then(|v| v.as_bool());
            }
            world.current_zone(row);
        })
        .await?;
        avatar::advance(&mut *context.write().await)
    }
}

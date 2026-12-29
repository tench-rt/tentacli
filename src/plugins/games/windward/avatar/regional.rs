use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{calls, data::Data, objects};

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    // GamePlayer.OnSetR2 publishes a saved regional DataNode on the player
    // prefab. It is scoped to the current zone, unlike the TCP profile.
    regional_data: Data,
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
            calls::update(world, row, "Player");
        })
        .await
    }
}

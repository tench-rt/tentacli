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
    // GameUnit.ChangeFaction sends OnFaction with Target.AllSaved.
    // The faction ID is the authoritative owner, independent of the host.
    faction_id: Int,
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
            calls::update(world, row, "Unit");
        })
        .await
    }
}

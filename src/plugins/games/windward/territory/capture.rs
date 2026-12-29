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
    // Capturable.CaptureCoroutine sends this notification separately
    // from OnFaction. OnAboutToCapture can change the eventual owner.
    previous_faction: Int,
    capturing_faction: Int,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        calls::arguments::<Arguments>(packet, 2)?;
        objects::record(packet, context, |world, row| {
            calls::target(world, row);
        })
        .await
    }
}

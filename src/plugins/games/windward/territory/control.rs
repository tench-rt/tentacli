use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    calls::{self, Flag},
    data::Data,
    objects,
};

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    // Capturable.OnCaptureTick indexes progress by faction. A fraction
    // of 1 wins control. The flag requests local tick audio.
    control: Data,
    audio: Flag,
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
            calls::update(world, row, "Unit");
        })
        .await
    }
}

use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    calls::{self, Float},
    objects,
};

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    // Ship.SetTO advances two local animation clocks in seconds. The
    // second clock also depends on relative movement speed.
    time: Float,
    motion_time: Float,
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
            calls::update(world, row, "Ship");
        })
        .await
    }
}

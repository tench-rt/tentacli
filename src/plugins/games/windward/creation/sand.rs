use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    calls::{self, Float, Vector3},
    objects,
};

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    // Clear Sand uses a center in world coordinates and a radius in the
    // same units. A transient creation has no network identity.
    position: Vector3,
    radius: Float,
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
            calls::spawn(world, row, "Effect");
        })
        .await
    }
}

use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    calls::{self, Flag, Vector2},
    objects,
};

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    // OnSetAxis applies left and right control vectors and a brake flag.
    // The vectors are steering inputs, not positions.
    move_axis: Vector2,
    tilt_axis: Vector2,
    brake: Flag,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        calls::arguments::<Arguments>(packet, 3)?;
        objects::record(packet, context, |world, row| {
            calls::update(world, row, "Unit");
        })
        .await
    }
}

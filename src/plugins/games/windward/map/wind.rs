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
    // GameWind.GetAt computes X = sin(angle), Z = cos(angle). Angles
    // are in degrees about Y. Strength is a scalar before local fog effects.
    target_angle: Float,
    target_strength: Float,
    wind_angle: Float,
    wind_strength: Float,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        calls::arguments::<Arguments>(packet, 4)?;
        objects::record(packet, context, |world, row| {
            world.current_zone(row);
        })
        .await
    }
}

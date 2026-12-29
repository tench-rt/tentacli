use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // ShimmerActions 0 plays the conversion effect. 1 also carries the
    // amount of coins converted to luck. Coordinates are world pixels.
    action: u8,
    #[br(if(action <= 1))]
    x: Option<f32>,
    #[br(if(action <= 1))]
    y: Option<f32>,
    #[br(if(action == 1))]
    coins: Option<i32>,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        Incoming::unpack(packet)?;
        Ok(vec![])
    }
}

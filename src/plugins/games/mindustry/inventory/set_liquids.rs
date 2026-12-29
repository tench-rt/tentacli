use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Fluid {
    // Liquid content ID for the current map. TypeIO.writeLiquid reserves -1 for null.
    liquid: i16,
    // New fractional volume for this liquid type.
    amount: f32,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Packed position of the receiving building.
    tile: u32,
    // Number of LiquidStack records. Only the listed volumes change
    // (InputHandler.setLiquids).
    count: u16,
    #[br(count = count)]
    liquids: Vec<Fluid>,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        Incoming::unpack(packet)?;
        super::stacks::apply(packet, context).await
    }
}

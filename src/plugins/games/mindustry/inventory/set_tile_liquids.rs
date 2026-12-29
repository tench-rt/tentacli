use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;

// SetTileLiquidsCallPacket shares the liquid ID and volume across all listed buildings.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Liquid content ID for the current map. TypeIO.writeLiquid reserves -1 for null.
    liquid: i16,
    // New liquid volume applied independently to each building.
    amount: f32,
    // Number of buildings to update.
    count: u16,
    // One Point2.pack word per tile, X in the high half and Y in the low half.
    #[br(count = count)]
    positions: Vec<u32>,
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

use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;

// SetLiquidCallPacket uses a float for fluid volume where SetItemCallPacket uses an integer.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Building whose liquid module changes, addressed by packed tile.
    tile: u32,
    // Liquid content ID for the current map. TypeIO.writeLiquid reserves -1 for null.
    liquid: i16,
    // Absolute volume remaining for this liquid, including fractional units.
    amount: f32,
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

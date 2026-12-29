use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::unit;

// DeconstructFinishCallPacket includes the removed block and builder. Neither belongs to the now vacant tile.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Packed tile position (Point2.pack). X occupies the high 16 bits, Y the low 16.
    tile: u32,
    // Type of the old building. Its tile may already be empty when inspected.
    block: u16,
    // Tagged unit responsible for removing the structure. A zero tag means no builder.
    builder: unit::Reference,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let t = Incoming::unpack(packet)?;
        super::changes::change(packet, context, t.tile, None, true).await
    }
}

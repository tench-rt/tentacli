use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;

// SetTileBlocksCallPacket writes the block and team before TypeIO.writeInts.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Replacement block type shared by the batch.
    block: u16,
    // Owner for every replacement in this message.
    team: u8,
    // Number of destination tiles, each encoded in one word.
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
        let t = Incoming::unpack(packet)?;
        super::changes::batch(packet, context, t.positions, Some(t.block), t.team).await
    }
}

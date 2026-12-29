use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;

// SetTeamsCallPacket writes the shared team after the array of packed positions.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Number of buildings to transfer to one owner.
    count: u16,
    // One Point2.pack word per tile, X in the high half and Y in the low half.
    #[br(count = count)]
    positions: Vec<u32>,
    // New team for every position in this batch.
    team: u8,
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
        super::changes::batch(packet, context, t.positions, None, t.team).await
    }
}

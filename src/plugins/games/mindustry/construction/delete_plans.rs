use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;

// TypeIO.writeInts counts queued Point2 positions, not bytes or pairs of coordinates.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Sync ID of the player issuing this action. The relay supplies it separately from the
    // unit the player controls.
    player_id: i32,
    // Number of team rebuild plans to drop from the queue.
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
        decode::describe(packet, context, None).await
    }
}

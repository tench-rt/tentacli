use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Sync ID of the player issuing this action. The relay supplies it separately from the
    // unit the player controls.
    player_id: i32,
    // Source inventory, addressed by the packed building position.
    tile: u32,
    // Item content ID for the current map. TypeIO.writeItem reserves -1 for null.
    item: i16,
    // Requested count. InputHandler can reduce it to the free capacity of the receiving unit.
    amount: i32,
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

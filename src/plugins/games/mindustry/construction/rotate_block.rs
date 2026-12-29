use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;

// RotateBlockCallPacket carries a direction flag. The final rotation arrives in building state.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Player requesting the rotation. A missing player may be encoded as -1.
    player_id: i32,
    // Position of the target building. The current rotation comes from its previous state.
    tile: u32,
    // InputHandler.rotateBlock adds one quarter turn for true and subtracts one for false,
    // wrapping modulo four.
    clockwise: u8,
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

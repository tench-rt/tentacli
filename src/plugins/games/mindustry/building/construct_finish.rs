use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::unit;

// ConstructFinishCallPacket.write appends a TypeIO configuration after the builder, rotation and team.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Packed tile position (Point2.pack). X occupies the high 16 bits, Y the low 16.
    tile: u32,
    // Finished block type replacing the temporary construction site.
    block: u16,
    // Tag 0 means no unit, 1 a controlled block by packed position and 2 a unit by sync ID.
    builder: unit::Reference,
    // Block orientation in quarter turns, normally 0..3.
    rotation: u8,
    // Server-assigned team ID for the new block.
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
        super::changes::change(packet, context, t.tile, Some(t.block), false).await
    }
}

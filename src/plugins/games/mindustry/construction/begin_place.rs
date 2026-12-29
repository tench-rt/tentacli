use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;
use crate::plugins::games::mindustry::unit::Reference;

// BeginPlace sends separate tile coordinates before the optional TypeIO build config.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Builder carrying out the plan. A zero TypeIO tag denotes no unit.
    unit: Reference,
    // Planned result block, even while the tile contains a construction site.
    block: u16,
    // Server-assigned team ID for the new block.
    team: u8,
    // Grid column and row in tiles, each sent as a full word.
    x: i32,
    y: i32,
    // Block orientation in quarter turns, normally 0..3.
    rotation: i32,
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
        decode::describe(packet, context, Some("config")).await
    }
}

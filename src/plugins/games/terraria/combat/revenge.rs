use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // CoinLossRevengeSystem.AddMarkerFromReader: a persistent marker for
    // a missing enemy, not an active NPC slot. Value is in copper coins.
    marker: i32,
    x: f32,
    y: f32,
    npc_net_id: i32,
    life_fraction: f32,
    npc_type: i32,
    ai_style: i32,
    coins: i32,
    base_value: f32,
    from_statue: u8,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        Incoming::unpack(packet)?;
        Ok(vec![])
    }
}

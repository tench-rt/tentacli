use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

// This is the player's standing with a faction, not a vendor UID.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // ShopkeeperPlayerHostility_t::WantedLevel for the receiving player.
    wanted_level: u8,
    // Counts for killings, hostile acts and involvement as an accessory.
    kills: u16,
    aggressions: u16,
    accessories: u16,
    // Shopkeeper group to which these counters apply.
    faction: u32,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        frame::unpack(packet, Incoming::unpack)?;
        Ok(vec![])
    }
}

use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // ARMR slot order in net.cpp, starting at zero. Helmet, breastplate, gloves, shoes,
    // shield, weapon, cloak, amulet, ring, mask.
    equipment_slot: u8,
    // New condition for the equipped item. Zero means broken.
    status: u8,
    // Only the extended ARMR form identifies the affected item.
    // When present, the client checks this type against the current slot before applying the
    // condition.
    #[br(try)]
    #[serde(skip_serializing_if = "Option::is_none")]
    item_type: Option<u16>,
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

use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::catalog;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // Main.TravelShopMaxSlots = 40 for this version. Zero pads unused offers.
    #[br(count = 40)]
    item_types: Vec<i16>,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let incoming = Incoming::unpack(packet)?;
        let mut row = serde_json::to_value(&incoming)?;
        let offers = incoming
            .item_types
            .iter()
            .filter(|ty| **ty != 0)
            .map(|ty| catalog::item(*ty))
            .collect::<Vec<_>>();
        row["offers"] = offers.into();
        packet.set_json(serialize_packet_json(&row)?);
        Ok(vec![])
    }
}

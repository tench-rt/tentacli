use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::catalog;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // The tracked research count is per item type, not a world item's slot.
    item_type: i16,
    sacrifices: u16,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let msg = Incoming::unpack(packet)?;
        let mut row = serde_json::to_value(&msg)?;
        row["item_name"] = catalog::item(msg.item_type).into();
        packet.set_json(serialize_packet_json(&row)?);
        Ok(vec![])
    }
}

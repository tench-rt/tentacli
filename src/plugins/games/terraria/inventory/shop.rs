use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::catalog;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // ShopOverride as consumed by MessageBuffer (S→C). The vanilla
    // SendData writer and the receiver disagree about the stack field.
    shop_slot: u8,
    item_type: i16,
    stack: i16,
    prefix: u8,
    price_copper: i32,
    // Bit 0 permits only a single purchase.
    flags: u8,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let item = Incoming::unpack(packet)?;
        let mut row = serde_json::to_value(&item)?;
        row["item_name"] = catalog::item(item.item_type).into();
        packet.set_json(serialize_packet_json(&row)?);
        Ok(vec![])
    }
}

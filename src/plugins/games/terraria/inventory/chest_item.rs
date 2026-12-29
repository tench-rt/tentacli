use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // SyncChestItem uses a byte slot within a chest, even in PC 329
    // where SyncChestSize can change the number of usable slots.
    chest_slot: u16,
    slot: u8,
    stack: i16,
    prefix: u8,
    item_type: i16,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let incoming = Incoming::unpack(packet)?;
        objects::record(packet, context, |world, row| {
            super::types::set_slot(
                world,
                Key::Chest(incoming.chest_slot),
                row,
                u16::from(incoming.slot),
                incoming.item_type,
                incoming.stack,
            );
        })
        .await
    }
}

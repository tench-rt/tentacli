use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // PlayerItemSlotID spans inventory, equipment, dyes, banks and loadouts.
    // Slot 58 is the cursor. Item type zero clears the slot.
    player_slot: u8,
    slot: u16,
    stack: i16,
    prefix: u8,
    item_type: i16,
    // Bit 0 marks a favorite. Bit 1 is the server's force-update flag.
    flags: u8,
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
                Key::Player(incoming.player_slot),
                row,
                incoming.slot,
                incoming.item_type,
                incoming.stack,
            );
        })
        .await
    }
}

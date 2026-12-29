use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // Chest.Resize truncates the previous contents when shrinking.
    chest_slot: u16,
    capacity: u16,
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
            let key = Key::Chest(incoming.chest_slot);
            world.update(key, row);
            let id = world.id(key);
            if let Some(items) = world
                .objects
                .get_mut(&id)
                .and_then(|c| c.get_mut("inventory"))
                .and_then(serde_json::Value::as_object_mut)
            {
                items.retain(|slot, _| slot.parse::<u16>().is_ok_and(|n| n < incoming.capacity));
            }
        })
        .await
    }
}

use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::catalog;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // Nonnegative IDs are NPC types. Negative values select events and
    // licenses, e.g. -4 Pumpkin Moon and -5 Frost Moon in MessageBuffer.
    player_index: i16,
    request: i16,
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
            if let Ok(slot) = u8::try_from(incoming.player_index)
                && slot < 255
            {
                world.reference(Key::Player(slot), row);
            }
            if incoming.request >= 0 {
                row["species"] = catalog::npc(incoming.request).into();
            }
        })
        .await
    }
}

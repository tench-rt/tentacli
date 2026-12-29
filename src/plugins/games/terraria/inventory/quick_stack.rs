use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // Clientbound QuickStacking.ReadBlockedChestList. The reverse
    // direction sends an inventory, so never decode it with this layout.
    #[br(assert(count <= 8000))]
    count: u32,
    #[br(count = count)]
    blocked: Vec<u16>,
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
            for slot in incoming.blocked {
                world.participant(Key::Chest(slot), row);
            }
        })
        .await
    }
}

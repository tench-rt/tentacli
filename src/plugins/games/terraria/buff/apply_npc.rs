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
    // AddNPCBuff requests a signed 16-bit duration measured in game ticks.
    npc_slot: u16,
    buff_type: u16,
    ticks: i16,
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
            row["buff_name"] = catalog::buff(incoming.buff_type).into();
            if let Ok(slot) = u8::try_from(incoming.npc_slot) {
                world.reference(Key::Npc(slot), row);
            }
        })
        .await
    }
}

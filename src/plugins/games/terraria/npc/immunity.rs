use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // Action 1 sets the hit immunity timer for damage from a given player.
    npc_slot: u16,
    action: u8,
    #[br(if(action == 1))]
    immunity_ticks: Option<i32>,
    #[br(if(action == 1))]
    attacker: Option<i16>,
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
            if let Ok(slot) = u8::try_from(incoming.npc_slot) {
                world.reference(Key::Npc(slot), row);
            }
            if let Some(attacker) = incoming
                .attacker
                .and_then(|n| u8::try_from(n).ok())
                .filter(|n| *n < 255)
            {
                world.participant(Key::Player(attacker), row);
            }
        })
        .await
    }
}

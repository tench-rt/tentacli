use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // Server-to-client DamageNPC identifies a particular slot generation.
    // A negative damage value explicitly deactivates it. Ordinary hits are
    // resolved by the game and cannot be subtracted verbatim from SyncNPC HP.
    npc_slot: u8,
    generation: u8,
    damage: i16,
    knockback: f32,
    // Signed horizontal direction -1, 0, +1 encoded as 0, 1, 2.
    direction: u8,
    critical: u8,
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
            let key = Key::Npc(incoming.npc_slot);
            if world.get(key).is_some_and(|npc| {
                npc["generation"].is_number() && npc["generation"] != incoming.generation
            }) {
                row["stale_generation"] = true.into();
            } else if incoming.damage < 0 {
                world.remove(key, row, true);
            } else {
                world.reference(key, row);
            }
        })
        .await
    }
}

use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // WorldUIAnchor selects the width of the reference. Type 3 has no
    // entity and 255 removes the bubble with no duration or emote.
    bubble: i32,
    anchor: u8,
    #[br(if(anchor == 0))]
    npc_slot: Option<u16>,
    #[br(if(anchor == 1))]
    player_slot: Option<u8>,
    #[br(if(anchor == 2))]
    projectile_key: Option<u32>,
    #[br(if(anchor != 255))]
    duration_ticks: Option<u16>,
    #[br(if(anchor != 255))]
    emoji: Option<u8>,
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
            if let Some(slot) = incoming.npc_slot.and_then(|n| u8::try_from(n).ok()) {
                world.reference(Key::Npc(slot), row);
            } else if let Some(slot) = incoming.player_slot {
                world.reference(Key::Player(slot), row);
            } else if let Some(key) = incoming.projectile_key {
                world.reference(Key::Projectile(key), row);
            }
        })
        .await
    }
}

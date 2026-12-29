use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::connection::{Live, Phase};
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // MessageBuffer case 60 uses tile coordinates, not the NPC's current
    // pixel position. State 1 is homeless, 2 assigns a room.
    npc_slot: u16,
    home_x: i16,
    home_y: i16,
    housing: u8,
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
        let slot = u8::try_from(incoming.npc_slot)?;
        let mut ask_name = false;
        let live = context
            .read()
            .await
            .get::<Live>()
            .is_some_and(|s| matches!(s.phase, Phase::Ready | Phase::Spawned));
        objects::record(packet, context, |world, row| {
            let key = Key::Npc(slot);
            ask_name = live
                && world.get(key).is_some_and(|npc| {
                    npc.get("home_x").is_none() && npc.get("given_name").is_none()
                });
            world.update(key, row);
        })
        .await?;
        if ask_name {
            let request = super::town_name::Request {
                npc_slot: incoming.npc_slot,
            };
            return Ok(vec![HandlerOutput::Packets(vec![request.pack()?])]);
        }
        Ok(vec![])
    }
}

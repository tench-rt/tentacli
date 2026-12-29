use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // MessageBuffer case 51 reuses the first byte as a player or NPC slot
    // depending on the action. Dials affect world time without an actor.
    slot: u8,
    action: u8,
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
            let meaning = match incoming.action {
                1 => "Summon Skeletron",
                2 => "Item sound",
                3 => "Use sundial",
                4 => "Mimic smoke",
                5 => "Register bestiary kill",
                6 => "Use moondial",
                _ => "World event",
            };
            row["opcode_meaning"] = meaning.into();
            match incoming.action {
                1 | 2 => world.reference(Key::Player(incoming.slot), row),
                4 => world.reference(Key::Npc(incoming.slot), row),
                _ => {}
            }
        })
        .await
    }
}

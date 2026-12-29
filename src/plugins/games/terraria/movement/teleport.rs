use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // Low two bits: player, NPC, player-to-player or acknowledgement.
    // Bit 2 uses the current position. Bit 3 carries effect-specific data.
    flags: u8,
    slot: i16,
    x: f32,
    y: f32,
    style: u8,
    #[br(if(flags & 8 != 0))]
    extra: Option<i32>,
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
            row["opcode_meaning"] = match incoming.flags & 3 {
                0 => "Teleport player",
                1 => "Teleport NPC",
                2 => "Teleport to player",
                _ => "Teleport acknowledgement",
            }
            .into();
            if let Ok(slot) = u8::try_from(incoming.slot) {
                let key = if incoming.flags & 3 == 1 {
                    Key::Npc(slot)
                } else {
                    Key::Player(slot)
                };
                if incoming.flags & 4 != 0 || incoming.flags & 3 == 3 {
                    world.reference(key, row);
                } else {
                    world.update(key, row);
                }
            }
        })
        .await
    }
}

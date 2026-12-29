use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // Portal color pair index, exit position (pixels) and exit velocity
    // (pixels per tick). The npc index occupies two bytes on this opcode.
    npc_slot: u16,
    portal: i16,
    x: f32,
    y: f32,
    velocity_x: f32,
    velocity_y: f32,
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
                world.update(Key::Npc(slot), row);
            }
        })
        .await
    }
}

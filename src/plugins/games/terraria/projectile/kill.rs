use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // The packed key survives slot reuse. The server may send non-finite
    // coordinates to keep the last known impact position (MessageBuffer 29).
    key: u32,
    x: f32,
    y: f32,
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
            let owner = incoming.key as u8;
            if owner != 255 {
                world.participant(Key::Player(owner), row);
            }
            world.remove(Key::Projectile(incoming.key), row, true);
        })
        .await
    }
}

use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // ParticleOrchestraSettings.DeserializeFrom: position in pixels,
    // movement vector, effect-specific data and the initiating player.
    effect: u8,
    x: f32,
    y: f32,
    movement_x: f32,
    movement_y: f32,
    info: i32,
    player_slot: u8,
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
            if incoming.player_slot < 255 {
                world.reference(Key::Player(incoming.player_slot), row);
            }
        })
        .await
    }
}

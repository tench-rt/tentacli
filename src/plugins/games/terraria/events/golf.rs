use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // GolfHelper.PutBallInCup_TextAndEffects receives cup tile coordinates,
    // stroke count and a local projectile index (not a ProjectileKey).
    player_slot: u8,
    cup_x: u16,
    cup_y: u16,
    hits: u16,
    projectile_index: u16,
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
            world.reference(Key::Player(incoming.player_slot), row);
        })
        .await
    }
}

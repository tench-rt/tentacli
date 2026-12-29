use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // The cannon tile and its discrete angle setting precede the ammo
    // selection and firing player. The setting is not an angle in radians.
    damage: i16,
    knockback: f32,
    tile_x: i16,
    tile_y: i16,
    angle_setting: i16,
    ammo: i16,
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
            world.participant(Key::Player(incoming.player_slot), row);
            world.reference(Key::Tile(incoming.tile_x, incoming.tile_y), row);
        })
        .await
    }
}

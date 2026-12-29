use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // A swing adds pick damage at a tile. The block may survive it.
    player_slot: u8,
    tile_x: i16,
    tile_y: i16,
    pick_damage: u8,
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

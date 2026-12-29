use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::catalog;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // Nebula booster origin in world pixels. The server broadcasts the
    // source player; which teammates are in range is evaluated locally.
    player_slot: u8,
    buff_type: u16,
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
            row["buff_name"] = catalog::buff(incoming.buff_type).into();
            world.reference(Key::Player(incoming.player_slot), row);
        })
        .await
    }
}

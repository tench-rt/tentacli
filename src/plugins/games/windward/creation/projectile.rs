use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    calls::{self, Byte, Float, Int, Vector3},
    objects,
};

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    // OnCreateEffect1 distinguishes the firing TNObject, the player's
    // TNet ID and the target TNObject. Duration is in game seconds.
    position: Vector3,
    yaw: Float,
    source_id: Int,
    faction_id: Int,
    player_id: Int,
    target_id: Int,
    strength: Float,
    duration: Float,
    quality: Byte,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let args = calls::arguments::<Arguments>(packet, 9)?;
        objects::record(packet, context, |world, row| {
            calls::spawn(world, row, "Effect");
            world.participant(world.key(args.source_id.0 as u32), row);
            world.participant(world.key(args.target_id.0 as u32), row);
            world.participant(objects::Key::Player(args.player_id.0), row);
        })
        .await
    }
}

use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    calls::{self, Int, StringArg},
    objects,
};

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    // OnPM travels through ForwardByName. Its recipient prefix and
    // the speaking player's ID have different roles.
    nickname: StringArg,
    player_id: Int,
    faction_id: Int,
    text: StringArg,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let args = calls::arguments::<Arguments>(packet, 4)?;
        objects::record(packet, context, |world, row| {
            let key = objects::Key::Player(args.player_id.0);
            if !world.reference(key, row) {
                row["name"] = row["nickname"].clone();
            }
        })
        .await
    }
}

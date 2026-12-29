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
    // OnMsg and OnMsg2 identify the speaker with a player ID, not the
    // UID of the chat service. The second form is for team chat.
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

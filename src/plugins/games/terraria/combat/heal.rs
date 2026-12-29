use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // Case 66 applies positive healing, clamped to the effective life cap.
    player_slot: u8,
    amount: i16,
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
            let key = Key::Player(incoming.player_slot);
            if let Some(card) = world.get(key)
                && let (Some(hp), Some(max)) = (card["life"].as_i64(), card["max_life"].as_i64())
            {
                row["life"] = (hp + i64::from(incoming.amount.max(0))).min(max).into();
                world.update(key, row);
            } else {
                world.reference(key, row);
            }
        })
        .await
    }
}

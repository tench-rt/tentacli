use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{avatar, calls, objects};

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Arguments {
    // CreatePlayer requests a temporary Prefabs/Player with the TCP ID as
    // its owner. Link that prefab to the existing roster card.
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        calls::arguments::<Arguments>(packet, 0)?;
        let mut avatar_uid = None;
        objects::record(packet, context.clone(), |world, row| {
            if row["prefab"] == "Prefabs/Player"
                && let Some(id) = row["creator_id"].as_i64()
            {
                let owner = id as i32;
                if calls::uid(row) != 0 {
                    world.avatars.insert(calls::uid(row), owner);
                    if world.local == Some(owner) {
                        avatar_uid = Some(calls::uid(row));
                    }
                }
                world.player(owner, row);
            } else {
                calls::spawn(world, row, "Prefab");
            }
        })
        .await?;
        match avatar_uid {
            Some(uid) => avatar::created(&mut *context.write().await, uid),
            None => Ok(vec![]),
        }
    }
}

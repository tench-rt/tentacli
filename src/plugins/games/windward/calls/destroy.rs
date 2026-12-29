use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::objects::{self, Key};

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Removed {
    uid: u32,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // TcpPlayer sends a batch both on join (missing scene objects) and
    // when a departing player loses several non-persistent creations.
    count: u16,
    #[br(count=count)]
    removed: Vec<Removed>,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let removed = Incoming::unpack(packet)?;
        objects::record(packet, context, |world, row| {
            if let Some(entries) = row["removed"].as_array_mut() {
                for (entry, object) in entries.iter_mut().zip(removed.removed) {
                    if let Some(id) = world.detach_avatar(object.uid) {
                        world.reference(Key::Player(id), entry);
                    } else {
                        world.remove(Key::Entity(object.uid), entry, true);
                    }
                }
            }
        })
        .await
    }
}

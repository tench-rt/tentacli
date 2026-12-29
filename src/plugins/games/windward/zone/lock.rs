use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{avatar, objects};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // A locked channel rejects persistent calls and object creation.
    #[br(assert(locked <= 1))]
    locked: u8,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        Incoming::unpack(packet)?;
        objects::record(packet, context.clone(), |world, row| {
            world.current_zone(row);
        })
        .await?;
        avatar::advance(&mut *context.write().await)
    }
}

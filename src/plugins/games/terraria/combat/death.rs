use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use super::types::Reason;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // A death keeps the player's slot. Unlike PlayerHurtV2, bit 0 means
    // PvP and the packet ends after the flags.
    player_slot: u8,
    source: Reason,
    damage: i16,
    direction: u8,
    flags: u8,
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
            incoming.source.describe(world, row);
            row["dead"] = true.into();
            row["life"] = 0.into();
            world.update(Key::Player(incoming.player_slot), row);
        })
        .await
    }
}

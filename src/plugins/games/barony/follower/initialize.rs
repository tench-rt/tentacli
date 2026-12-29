use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

// NPCI repeats the follower's stats when entering a level. The monster
// type here occupies a single byte despite SUMM's 32-bit type.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // World ID attached to this follower on the new level.
    uid: u32,
    // Experience level of the ally, independent of the dungeon floor.
    level: u8,
    // Initial current and maximum health for subsequent NPCU updates.
    hp: i16,
    max_hp: i16,
    monster_type: u8,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        frame::unpack(packet, Incoming::unpack)?;
        Ok(vec![])
    }
}

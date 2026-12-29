use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::fields::TailText;
use crate::plugins::games::barony::frame;

// LVLC also serves as a periodic check. Branch, seed and UID baseline
// distinguish maps with the same displayed level number.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Selects the normal or secret branch of the dungeon.
    secret_level: u8,
    // Seed the client uses to regenerate the floor from local assets.
    map_seed: u32,
    // Starting value restored into entity_uids before map generation (net.cpp).
    last_entity_uid: u32,
    // Floor number within the selected branch.
    level: u8,
    // Optional map name occupying the remaining bytes.
    custom_map: TailText,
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

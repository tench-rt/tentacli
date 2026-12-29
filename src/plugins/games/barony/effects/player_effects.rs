use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use super::types::{Mask, Strengths};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

// The second UPEF mask marks effects about to expire. No timers are sent.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Status effects on the receiving player. Each set bit addresses an effect in stat.hpp.
    active_effects: Mask,
    low_duration_effects: Mask,
    // Count of the sparse strength list. A set effect bit need not have an entry.
    strength_count: u8,
    #[br(args(strength_count))]
    #[serde(flatten)]
    strengths: Strengths,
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

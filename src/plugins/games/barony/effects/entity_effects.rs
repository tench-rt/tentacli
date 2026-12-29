use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use super::types::{Mask, Strengths};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Creature whose effects changed. The host sends UPEF for the local player.
    uid: u32,
    // One bit per effect. Effect n is bit n % 8 of byte n / 8 (stat.hpp).
    active_effects: Mask,
    // Number of explicit (effect ID, strength) pairs following the bit set.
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

use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::fields::TailText;
use crate::plugins::games::barony::frame;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Current and maximum hit points for the target bar.
    hp: i16,
    max_hp: i16,
    // Health before this change, used to show the amount gained or lost.
    old_hp: i16,
    // World entity to which the health bar and both effect masks belong.
    uid: u32,
    // Bit 0 requests a low-priority tick. Bits 1..7 select the DamageGib style when enabled.
    damage_flags: u8,
    // Unlike UPEF these are big-endian words (net.cpp, ENHP). Each mask
    // spans five words, placing the target name at datagram byte 55.
    status_effects: [u32; 5],
    // Same bit numbering as status_effects. Set bits warn that an effect is expiring.
    low_duration_effects: [u32; 5],
    name: TailText,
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

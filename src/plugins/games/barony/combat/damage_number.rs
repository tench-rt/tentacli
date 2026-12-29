use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Entity above which the client draws the feedback.
    uid: u32,
    // Signed display amount. This message does not replace the target HP total.
    damage: i16,
    // DamageGib visual category for the floating indicator.
    gib: u8,
    // DMGG display mode in net.cpp. 0 = number, 1 = miss, 2 = sprite, 3 = guard.
    display: u8,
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

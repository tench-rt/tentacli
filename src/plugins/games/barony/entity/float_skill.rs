use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::fields::Fixed;
use crate::plugins::games::barony::frame;

// ENFS encodes an fskill with eight fractional bits.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    uid: u32,
    // Slot in this entity's fskill array. Each behavior assigns its own meaning.
    skill: u8,
    // Signed replacement value for this slot, in steps of 1/256.
    value: Fixed<i16, 256>,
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

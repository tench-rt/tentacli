use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

// The same index can mean different things for doors and levers. The event
// tracker resolves the entity behavior by UID before describing the update.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    uid: u32,
    // Index in Entity::skill, a per-behavior array of integers.
    skill: u8,
    // Replacement word. Preserve its bits because some behaviors interpret it as a signed
    // number.
    value: u32,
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

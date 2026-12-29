use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Entity whose pair of integer state slots is being replaced.
    uid: u32,
    // Stage 1 sets skills 3/4. Stage 2 sets skills 7/8.
    stage: u8,
    // Value for skill[3] or skill[7], selected by stage.
    first: u8,
    // Companion value for skill[4] or skill[8] on the same entity.
    second: u8,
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

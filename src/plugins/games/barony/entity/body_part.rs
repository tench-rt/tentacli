use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Owner of the limb. The child is addressed by index below.
    uid: u32,
    // Position in the parent's children list (net.cpp, serverUpdateEntityBodypart).
    body_part: u8,
    // Model shown for this limb, including equipment changes.
    sprite: u32,
    // Local bit 0 hides the limb. Bit 1 requests dithered invisibility. ENTU uses different
    // bit positions for these two effects.
    flags: u8,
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

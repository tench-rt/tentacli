use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::fields::Fixed;
use crate::plugins::games::barony::frame;

// GHFS is a ghost bounce, encoded as an unsigned 1/256 float skill.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    uid: u32,
    // Index of the floating-point state variable on the ghost.
    skill: u8,
    // GHFS reads both bytes as unsigned. ENFS interprets the same width as signed.
    value: Fixed<u16, 256>,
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

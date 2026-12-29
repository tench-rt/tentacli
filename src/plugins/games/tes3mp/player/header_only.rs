use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::{SharedContext, prelude::*};

// PacketPlayerBehavior, PacketPlayerInput and PacketPlayerRest are
// placeholders in 0.8.1. They transmit only the player header.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Header {
    guid: u64,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        Header::unpack(packet)?;
        Ok(vec![])
    }
}
